//! Structured faceted [`FilterBar`] with segmented pill chips, single- & multi-value
//! facet popovers with live counts, and full keyboard grammar.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use smallvec::SmallVec;

use crate::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable, FontWeight, HighlightStyle, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, RenderOnce, ScrollStrategy, SharedString, StyleRefinement, Styled, StyledText,
    Subscription, UniformListScrollHandle, Window, anchored, deferred, div, ease_out_quint,
    prelude::*, px, transparent_black, uniform_list,
};
use crate::icons::{Icon, IconSize, LucideIcon};

#[cfg(test)]
use super::cursor_blink::CursorBlink;
use super::feedback::Spinner;
use super::input::{Input, InputEvent, InputState, input_actions};
use super::theme::{ANIM_FAST, ActiveTheme, ComponentSize, Theme, tabular_numerals};
use super::tooltip::Tooltip;

/// Maximum logical width for a single-value chip segment before ellipsizing.
const MAX_SINGLE_VALUE_WIDTH: f32 = 200.0;
/// Maximum logical width for the primary value inside a multi-value chip (`value +N`).
const MAX_MULTI_VALUE_WIDTH: f32 = 148.0;
/// Maximum logical width for a field label inside a chip before ellipsizing.
const MAX_FIELD_LABEL_WIDTH: f32 = 140.0;
/// Combined character length threshold below which a 2-value clause renders inline (`a, b`).
const INLINE_PAIR_MAX_CHARS: usize = 24;
/// Character threshold above which a single value attaches a full-value hover tooltip.
const VALUE_TOOLTIP_MIN_CHARS: usize = 22;
/// Character threshold above which a popover facet option attaches a full-label hover tooltip.
const FACET_TOOLTIP_MIN_CHARS: usize = 36;
/// Character threshold above which a code-pill action row attaches a full-value hover tooltip.
const PILL_TOOLTIP_MIN_CHARS: usize = 26;
/// Maximum values listed individually inside a chip hover tooltip before summarizing `+N more`.
const TOOLTIP_MAX_LISTED_VALUES: usize = 10;

/// Detects slash-delimited regex input typed into a standard filter field, e.g. `/prod.*east/`
/// or `/foo|bar/i`, without mistaking slash-separated values like `us-east/prod-1`.
pub fn parse_slash_regex(input: &str) -> Option<&str> {
    let trimmed = input.trim();
    let rest = trimmed.strip_prefix('/')?;
    let inner = rest
        .strip_suffix("/i")
        .or_else(|| rest.strip_suffix('/'))?;
    let body = inner.trim();
    (!body.is_empty()).then_some(body)
}

/// Inserts ASCII thousands commas into a count (`949757` -> `"949,757"`).
fn format_count(n: usize) -> String {
    let s = n.to_string();
    if s.len() <= 3 {
        return s;
    }
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Sanitizes highlight byte ranges so they are strictly sorted, non-overlapping, in-bounds,
/// and aligned to UTF-8 character boundaries in `text` before passing to [`StyledText`].
fn sanitize_highlights(text: &str, ranges: &[Range<usize>]) -> Vec<Range<usize>> {
    if text.is_empty() || ranges.is_empty() {
        return Vec::new();
    }
    let len = text.len();
    let mut valid: Vec<Range<usize>> = ranges
        .iter()
        .filter_map(|r| {
            let start = r.start.min(len);
            let end = r.end.min(len);
            (start < end && text.is_char_boundary(start) && text.is_char_boundary(end))
                .then_some(start..end)
        })
        .collect();
    if valid.is_empty() {
        return valid;
    }
    valid.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.end.cmp(&b.end)));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(valid.len());
    for r in valid {
        if let Some(last) = merged.last_mut()
            && r.start <= last.end
        {
            last.end = last.end.max(r.end);
        } else {
            merged.push(r);
        }
    }
    merged
}

/// Allocation-free ASCII case-insensitive substring check with Unicode fallback.
#[inline]
fn contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        let first_lo = n[0].to_ascii_lowercase();
        let first_hi = n[0].to_ascii_uppercase();
        let last_start = h.len() - n.len();
        let mut i = 0;
        while i <= last_start {
            let b = h[i];
            if (b == first_lo || b == first_hi) && h[i..i + n.len()].eq_ignore_ascii_case(n) {
                return true;
            }
            i += 1;
        }
        false
    } else {
        haystack.to_lowercase().contains(&needle.to_lowercase())
    }
}

/// Comparison operator inside a [`FilterClause`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterOperator {
    /// Exact single-value match (`=`).
    Eq,
    /// Single-value exclusion (`!=`).
    Neq,
    /// Multi-value set membership (`is one of`).
    OneOf,
    /// Multi-value set exclusion (`is not one of`).
    NotOneOf,
    /// Case-insensitive multi-term substring match (`contains`).
    Contains,
    /// Regular expression match (`~`).
    Regex,
}

impl FilterOperator {
    /// Compact label displayed inside filter chips and operator menus.
    pub fn label(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Neq => "!=",
            Self::OneOf => "is one of",
            Self::NotOneOf => "is not one of",
            Self::Contains => "contains",
            Self::Regex => "~",
        }
    }

    /// Short description shown next to the operator symbol in the operator picker.
    pub fn description(self) -> &'static str {
        match self {
            Self::Eq => "is",
            Self::Neq => "is not",
            Self::OneOf => "any of several values",
            Self::NotOneOf => "none of several values",
            Self::Contains => "matches text terms",
            Self::Regex => "matches regex",
        }
    }

    /// Returns `true` when this operator accepts multiple checkbox-selected values.
    pub fn is_multi(self) -> bool {
        matches!(self, Self::OneOf | Self::NotOneOf)
    }

    /// Returns `true` when this operator holds a single pattern (`contains` or `~`).
    pub fn is_pattern(self) -> bool {
        matches!(self, Self::Contains | Self::Regex)
    }
}

/// Active preview bucket when inspecting a pattern operator (`contains` or `~`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FilterPreviewTab {
    /// Values satisfying the pattern.
    #[default]
    Matched,
    /// Values not satisfying the pattern (inspect-only).
    Unmatched,
}

/// Summary counts displayed in the `Matched (N)` / `Unmatched (M)` preview header tabs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterPreviewSummary {
    /// Total distinct values matching the pattern (`None` while loading or unknown).
    pub matched_count: Option<usize>,
    /// Total distinct values not matching the pattern (`None` while loading or unknown).
    pub unmatched_count: Option<usize>,
}

/// Segment inside a popover footer hint line (plain text or inline monospace code badge).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterHintSegment {
    /// Plain muted hint text.
    Text(SharedString),
    /// Inline monospace code chip (e.g. `"/regex/"`, `"(?-i)"`).
    Code(SharedString),
}

impl FilterHintSegment {
    /// Creates a plain-text hint segment.
    pub fn text(s: impl Into<SharedString>) -> Self {
        Self::Text(s.into())
    }

    /// Creates an inline monospace code segment.
    pub fn code(s: impl Into<SharedString>) -> Self {
        Self::Code(s.into())
    }
}

/// Schema definition for one filterable field (e.g. `Provider`, `Model`, `Key`).
#[derive(Clone, Debug)]
pub struct FilterFieldDef {
    /// Stable programmatic field key (e.g. `"provider"`).
    pub key: SharedString,
    /// Human-readable label shown in chips & suggestions (e.g. `"Provider"`).
    pub label: SharedString,
    /// Permitted operators for this field.
    pub operators: Vec<FilterOperator>,
    /// Optional short hint shown in the field picker.
    pub hint: Option<SharedString>,
}

impl FilterFieldDef {
    /// Creates a new field supporting `=`, `!=`, and `is one of` by default.
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            operators: vec![
                FilterOperator::Eq,
                FilterOperator::OneOf,
                FilterOperator::Neq,
            ],
            hint: None,
        }
    }

    /// Overrides the allowed [`FilterOperator`]s for this field.
    pub fn operators(mut self, operators: impl IntoIterator<Item = FilterOperator>) -> Self {
        self.operators = operators.into_iter().collect();
        self
    }

    /// Adds a subtle right-aligned hint shown in the field picker dropdown.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// One suggested facet value or pattern action row in the [`FilterBar`] popover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterFacetOption {
    /// Underlying filter value (e.g. `"anthropic"`, or raw regex/contains pattern).
    pub value: SharedString,
    /// Display label (defaults to `value`).
    pub label: SharedString,
    /// Optional facet match count (e.g. `Some(309)`), formatted right-aligned when `detail` is `None`.
    pub count: Option<usize>,
    /// Optional UTF-8 byte ranges in `label` to highlight (e.g. fuzzy or regex match spans).
    pub highlights: Vec<Range<usize>>,
    /// When set alongside `code_pill`, renders a clean action row: `<prefix> <code-pill>`
    /// (e.g. `Match values containing [prod]`, `Match regex [/foo|bar/]`, `Use [prod]`).
    pub action_prefix: Option<SharedString>,
    /// Monospace rounded pill shown next to `action_prefix` (ellipsizes internally on long input).
    pub code_pill: Option<SharedString>,
    /// Optional right-aligned summary text overriding `count` (e.g. `"3 matches · 952,046 records"`).
    pub detail: Option<SharedString>,
    /// Tints `detail` in the theme's warning color (e.g. when `0 matches`).
    pub warning_detail: bool,
    /// Optional operator override applied when committing this option (e.g. `Contains`, `Regex`,
    /// or `Eq` when clicking a matched preview row to narrow to a single exact value).
    pub target_operator: Option<FilterOperator>,
    /// Renders `label` in the theme's monospace font (used for pattern preview values).
    pub monospace: bool,
    /// Marks the row as inspect-only (cannot be clicked or highlighted by keyboard arrows; used
    /// for `Unmatched` preview items).
    pub disabled: bool,
}

impl FilterFacetOption {
    /// Creates a facet option with optional count.
    pub fn new(value: impl Into<SharedString>, count: Option<usize>) -> Self {
        let value = value.into();
        Self {
            label: value.clone(),
            value,
            count,
            highlights: Vec::new(),
            action_prefix: None,
            code_pill: None,
            detail: None,
            warning_detail: false,
            target_operator: None,
            monospace: false,
            disabled: false,
        }
    }

    /// Overrides the display label independently of `value`.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Sets UTF-8 byte ranges inside `label` to highlight as matched text.
    pub fn highlights(mut self, ranges: impl IntoIterator<Item = Range<usize>>) -> Self {
        self.highlights = ranges.into_iter().collect();
        self
    }

    /// Configures this row as an action pill: `<prefix> <code_pill>` (e.g. `Match regex` + `/foo/`).
    pub fn action_pill(
        mut self,
        prefix: impl Into<SharedString>,
        code_pill: impl Into<SharedString>,
    ) -> Self {
        self.action_prefix = Some(prefix.into());
        self.code_pill = Some(code_pill.into());
        self
    }

    /// Sets custom right-aligned summary text (takes precedence over numeric `count`).
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Tints the right-aligned `detail` with the theme's warning color (e.g. zero-match indicator).
    pub fn warning_detail(mut self, warning: bool) -> Self {
        self.warning_detail = warning;
        self
    }

    /// Overrides the operator used when this option is selected (e.g. switching `=` -> `contains` / `~`).
    pub fn target_operator(mut self, operator: FilterOperator) -> Self {
        self.target_operator = Some(operator);
        self
    }

    /// Renders `label` using the theme's monospace font family.
    pub fn monospace(mut self, monospace: bool) -> Self {
        self.monospace = monospace;
        self
    }

    /// Marks this option as inspect-only (skipped by keyboard navigation and ignored on click).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Borrowed query context passed to a rich [`FacetQueryProvider`].
#[derive(Clone, Copy, Debug)]
pub struct FilterFacetQuery<'a> {
    /// Currently committed sibling clauses.
    pub clauses: &'a [FilterClause],
    /// Field key currently being edited.
    pub field: &'a str,
    /// Active operator for this draft (`FilterOperator::Regex` when `/regex/` shortcut is active).
    pub operator: FilterOperator,
    /// Raw text currently typed in the filter input.
    pub raw_query: &'a str,
    /// Effective search or pattern text (trimmed `raw_query`, or inner regex body when `via_slash_regex`).
    pub query: &'a str,
    /// `true` when regex preview was activated via `/regex/` shortcut from a non-pattern operator.
    pub via_slash_regex: bool,
    /// Already-checked pending values in a multi-value draft (`OneOf` / `NotOneOf`).
    pub pending: &'a [SharedString],
    /// Currently selected preview tab (`Matched` or `Unmatched`).
    pub preview_tab: FilterPreviewTab,
}

/// Owned snapshot of an active value-step query emitted to an optional async observer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterFacetRequest {
    /// Currently committed sibling clauses.
    pub clauses: Vec<FilterClause>,
    /// Field key currently being edited.
    pub field: SharedString,
    /// Effective operator (`FilterOperator::Regex` when `/regex/` shortcut is active).
    pub operator: FilterOperator,
    /// Raw text typed in the input.
    pub raw_query: String,
    /// Effective trimmed search or pattern query.
    pub query: String,
    /// `true` when regex preview was activated via `/regex/` shortcut.
    pub via_slash_regex: bool,
    /// Active preview tab (`Matched` or `Unmatched`).
    pub preview_tab: FilterPreviewTab,
}

/// Structured popover data returned by a [`FacetQueryProvider`].
#[derive(Clone, Debug, Default)]
pub struct FilterFacetResponse {
    /// Ordered popover rows (action pills and/or facet values).
    pub options: Vec<FilterFacetOption>,
    /// Optional inline input placeholder shown for the active draft operator/field when the
    /// input query is empty (overrides the neutral default placeholder).
    pub placeholder: Option<SharedString>,
    /// Inline validation error (e.g. invalid regex syntax). When `Some`, Enter is blocked and the
    /// error is rendered inside the popover.
    pub error: Option<SharedString>,
    /// Optional `Matched (N)` / `Unmatched (M)` preview header tab metadata.
    pub preview: Option<FilterPreviewSummary>,
    /// Optional header text displayed above the list (when `preview` is `None`).
    pub header: Option<SharedString>,
    /// Optional footer hint segments (plain text + inline code chips).
    pub footer: Option<Vec<FilterHintSegment>>,
    /// Optional empty-state message overriding `"No matching values"`.
    pub empty_message: Option<SharedString>,
    /// Unchecked values offered via a `"Select all N"` button in multi-value mode.
    pub select_all_values: Vec<SharedString>,
    /// Shows a subtle spinner in the preview header while remote suggestions load.
    pub loading: bool,
}

/// Rich callback computing suggestions, match highlights, preview tabs, validation errors,
/// and contextual hints from a [`FilterFacetQuery`].
pub type FacetQueryProvider =
    Rc<dyn Fn(&FilterFacetQuery<'_>) -> FilterFacetResponse + 'static>;

/// One committed structured filter predicate (`Provider = anthropic` or `Model is one of ...`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterClause {
    /// Field key (matches [`FilterFieldDef::key`]).
    pub field: SharedString,
    /// Field display label.
    pub field_label: SharedString,
    /// Comparison operator.
    pub operator: FilterOperator,
    /// Selected value(s). Single-value operators have 1 entry; multi-value operators have 1+.
    pub values: SmallVec<[SharedString; 4]>,
}

impl FilterClause {
    /// Formats the selected value(s) compactly for plain-text display.
    ///
    /// Two short values join inline (`"OpenAI, Anthropic"`); longer pairs or 3+ values
    /// show the first value followed by `"+N"` so wide tokens (e.g. UUIDs) stay compact.
    pub fn values_summary(&self) -> String {
        match self.values.len() {
            0 => String::new(),
            1 => self.values[0].to_string(),
            2 if self.values[0].chars().count() + self.values[1].chars().count()
                <= INLINE_PAIR_MAX_CHARS =>
            {
                format!("{}, {}", self.values[0], self.values[1])
            }
            n => format!("{}, +{}", self.values[0], n - 1),
        }
    }

    /// Returns `(primary_text, extra_count)` for structured single-line chip rendering,
    /// where `extra_count` is rendered as a dedicated `+N` pill badge when present.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn chip_value_parts(&self) -> (SharedString, Option<usize>) {
        display_value_parts(&self.values)
    }

    /// Returns `true` when the chip value is multi-value or long enough to truncate,
    /// warranting a full-value hover tooltip.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn needs_value_tooltip(&self) -> bool {
        self.values.len() > 1
            || self
                .values
                .first()
                .is_some_and(|v| v.chars().count() > VALUE_TOOLTIP_MIN_CHARS)
    }

    /// Evaluates whether a candidate field value satisfies this clause.
    pub fn matches_value(&self, candidate: &str) -> bool {
        match self.operator {
            FilterOperator::Eq => self.values.iter().any(|v| v.as_ref() == candidate),
            FilterOperator::Neq => self.values.iter().all(|v| v.as_ref() != candidate),
            FilterOperator::OneOf => self.values.iter().any(|v| v.as_ref() == candidate),
            FilterOperator::NotOneOf => self.values.iter().all(|v| v.as_ref() != candidate),
            FilterOperator::Contains => self.values.iter().any(|v| {
                let mut terms = v.split_whitespace().peekable();
                terms.peek().is_some()
                    && terms.all(|term| contains_case_insensitive(candidate, term))
            }),
            FilterOperator::Regex => self.values.iter().any(|v| {
                let pat = v.trim();
                !pat.is_empty()
                    && regex::Regex::new(&format!("(?i:{pat})"))
                        .is_ok_and(|re| re.is_match(candidate))
            }),
        }
    }
}

/// Events emitted by [`FilterBarState`].
#[derive(Clone, Debug)]
pub enum FilterBarEvent {
    /// Emitted whenever the list of committed [`FilterClause`]s changes.
    Change(Vec<FilterClause>),
}

/// Reactive callback computing dynamic facet options & counts given active sibling clauses.
pub type FacetProvider =
    Rc<dyn Fn(&[FilterClause], &str, &str) -> Vec<FilterFacetOption> + 'static>;

/// Optional formatter turning `(field_key, raw_value)` into a human-readable display label
/// for chips, draft previews, and hover tooltips while keeping [`FilterClause::values`] on raw IDs.
pub type ValueLabelFormatter = Rc<dyn Fn(&str, &str) -> SharedString + 'static>;

fn format_value_label(
    formatter: Option<&ValueLabelFormatter>,
    field: &str,
    raw: &SharedString,
) -> SharedString {
    match formatter {
        Some(fmt) => fmt(field, raw.as_ref()),
        None => raw.clone(),
    }
}

fn display_value_parts(labels: &[SharedString]) -> (SharedString, Option<usize>) {
    match labels.len() {
        0 => (SharedString::default(), None),
        1 => (labels[0].clone(), None),
        2 if labels[0].chars().count() + labels[1].chars().count() <= INLINE_PAIR_MAX_CHARS => (
            SharedString::from(format!("{}, {}", labels[0], labels[1])),
            None,
        ),
        n => (labels[0].clone(), Some(n - 1)),
    }
}

#[derive(Clone, Debug)]
enum FilterDraft {
    /// Choosing a field (`Provider`, `Model`, ...).
    Field,
    /// Choosing an operator for `field`.
    Operator {
        field: SharedString,
        field_label: SharedString,
    },
    /// Choosing a single value from facet suggestions.
    SingleValue {
        field: SharedString,
        field_label: SharedString,
        operator: FilterOperator,
    },
    /// Toggling one or more values via checkboxes, then pressing Enter.
    MultiValue {
        field: SharedString,
        field_label: SharedString,
        operator: FilterOperator,
        pending: SmallVec<[SharedString; 4]>,
    },
}

struct CachedFacets {
    field: SharedString,
    operator: FilterOperator,
    raw_query: String,
    preview_tab: FilterPreviewTab,
    pending: SmallVec<[SharedString; 4]>,
    response: Rc<FilterFacetResponse>,
}

/// Interactive state entity backing a [`FilterBar`].
pub struct FilterBarState {
    fields: Vec<FilterFieldDef>,
    clauses: Vec<FilterClause>,
    /// Original `(index, clause)` held aside while editing an existing committed chip so
    /// cancelling (Escape or clicking outside) restores it cleanly without losing the filter.
    editing_original: Option<(usize, FilterClause)>,
    draft: FilterDraft,
    /// Mirror of `input.value()` kept synchronously readable for `&self` facet queries.
    query: String,
    /// Embedded single-line [`InputState`] providing native caret movement, selection,
    /// clipboard, undo/redo, IME composition, and horizontal scrolling.
    input: Entity<InputState>,
    _input_subscription: Subscription,
    preview_tab: FilterPreviewTab,
    open: bool,
    highlighted: usize,
    unique_fields: bool,
    slash_regex_shortcut: bool,
    placeholder: SharedString,
    facet_provider: FacetProvider,
    facet_query_provider: Option<FacetQueryProvider>,
    on_facet_request: Option<Rc<dyn Fn(FilterFacetRequest, &mut App) + 'static>>,
    last_notified_request: Option<FilterFacetRequest>,
    value_label: Option<ValueLabelFormatter>,
    cached_facets: RefCell<Option<CachedFacets>>,
    scroll_handle: UniformListScrollHandle,
    focus_handle: FocusHandle,
}

impl EventEmitter<FilterBarEvent> for FilterBarState {}

impl Focusable for FilterBarState {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

fn active_facet_index(options: &[FilterFacetOption], highlighted: usize) -> Option<usize> {
    if options.get(highlighted).is_some_and(|opt| !opt.disabled) {
        Some(highlighted)
    } else {
        options.iter().position(|opt| !opt.disabled)
    }
}

impl FilterBarState {
    /// Creates a new [`FilterBarState`] with the given schema `fields` and dynamic `facet_provider`.
    pub fn new(
        fields: Vec<FilterFieldDef>,
        facet_provider: impl Fn(&[FilterClause], &str, &str) -> Vec<FilterFacetOption> + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(cx)
                .placeholder("Filter by field, operator, value...")
                .size(ComponentSize::Sm)
                .content_px(px(0.))
        });
        let input_subscription = cx.subscribe(&input, |this, inp, event: &InputEvent, cx| {
            match event {
                InputEvent::Change(val) => {
                    this.query = val.to_string();
                    if this.query.trim().is_empty() {
                        this.preview_tab = FilterPreviewTab::Matched;
                    }
                    this.open = true;
                    this.highlighted = 0;
                    this.invalidate_facet_cache();
                    this.notify_facet_observer(cx);
                    cx.notify();
                }
                InputEvent::Submit(_) => {
                    if !inp.read(cx).has_marked_text() {
                        this.commit_step(cx);
                    }
                }
                InputEvent::Focus | InputEvent::Blur => {
                    cx.notify();
                }
                InputEvent::CommittedChange(_) | InputEvent::AcceptSuggestion(_) => {}
            }
        });
        Self {
            fields,
            clauses: Vec::new(),
            editing_original: None,
            draft: FilterDraft::Field,
            query: String::new(),
            input,
            _input_subscription: input_subscription,
            preview_tab: FilterPreviewTab::Matched,
            open: false,
            highlighted: 0,
            unique_fields: false,
            slash_regex_shortcut: false,
            placeholder: "Filter by field, operator, value...".into(),
            facet_provider: Rc::new(facet_provider),
            facet_query_provider: None,
            on_facet_request: None,
            last_notified_request: None,
            value_label: None,
            cached_facets: RefCell::new(None),
            scroll_handle: UniformListScrollHandle::new(),
            focus_handle: cx.focus_handle(),
        }
    }

    /// Returns the embedded [`InputState`] entity backing the inline text field.
    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    #[cfg(test)]
    pub(crate) fn blink<'a>(&self, cx: &'a App) -> &'a CursorBlink {
        self.input.read(cx).blink()
    }

    fn set_query(&mut self, value: String, cx: &mut Context<Self>) {
        self.query = value.clone();
        self.input
            .update(cx, |inp, cx| inp.set_value_silent(value, cx));
    }

    fn clear_query(&mut self, cx: &mut Context<Self>) {
        if !self.query.is_empty() || !self.input.read(cx).value().is_empty() {
            self.set_query(String::new(), cx);
        }
    }

    fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        let fh = self.input.read(cx).focus_handle(cx);
        if !fh.is_focused(window) {
            window.focus(&fh, cx);
        }
    }

    /// Sets the placeholder text shown when no filters are active.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Enforces at most one clause per field: committing a new clause for an already-filtered
    /// field replaces its existing clause in place.
    pub fn unique_fields(mut self, unique: bool) -> Self {
        self.unique_fields = unique;
        self
    }

    /// Enables typing `/pattern/` in a non-pattern operator (such as `=` or an empty `is one of`)
    /// to switch into [`FilterOperator::Regex`] preview when the active field allows
    /// [`FilterOperator::Regex`]. Disabled by default so literal slash-delimited values (such as
    /// file paths) are never unexpectedly treated as regular expressions.
    pub fn slash_regex_shortcut(mut self, enabled: bool) -> Self {
        self.slash_regex_shortcut = enabled;
        self
    }

    /// Installs a rich [`FacetQueryProvider`] returning suggestions, match highlights,
    /// `Matched`/`Unmatched` preview tabs, validation errors, and contextual footer hints.
    pub fn facet_query_provider(
        mut self,
        provider: impl Fn(&FilterFacetQuery<'_>) -> FilterFacetResponse + 'static,
    ) -> Self {
        self.facet_query_provider = Some(Rc::new(provider));
        self
    }

    /// Installs an observer notified (via deferred dispatch) whenever the active value-step
    /// query, operator, or preview tab changes — useful for debounced remote facet fetches on
    /// truncated datasets.
    pub fn on_facet_request(
        mut self,
        observer: impl Fn(FilterFacetRequest, &mut App) + 'static,
    ) -> Self {
        self.on_facet_request = Some(Rc::new(observer));
        self
    }

    /// Sets a display-name formatter mapping `(field_key, raw_value)` to a readable label for
    /// chips, draft previews, and tooltips while keeping [`FilterClause::values`] on raw IDs.
    pub fn value_label(
        mut self,
        formatter: impl Fn(&str, &str) -> SharedString + 'static,
    ) -> Self {
        self.value_label = Some(Rc::new(formatter));
        self
    }

    /// Invalidates cached facet suggestions and re-renders the bar (e.g. after async facet
    /// values or display names arrive).
    pub fn invalidate_facets(&mut self, cx: &mut Context<Self>) {
        self.invalidate_facet_cache();
        cx.notify();
    }

    /// Returns `true` when the popover menu is currently open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the currently selected pattern preview tab (`Matched` or `Unmatched`).
    pub fn preview_tab(&self) -> FilterPreviewTab {
        self.preview_tab
    }

    /// Switches the active pattern preview tab (`Matched` or `Unmatched`).
    pub fn set_preview_tab(&mut self, tab: FilterPreviewTab, cx: &mut Context<Self>) {
        if self.preview_tab != tab {
            self.preview_tab = tab;
            self.highlighted = 0;
            self.invalidate_facet_cache();
            self.notify_facet_observer(cx);
            cx.notify();
        }
    }

    /// Programmatically opens the popover directly on `field_key` with `operator` and `initial_query`.
    pub fn open_field_value(
        &mut self,
        field_key: &str,
        operator: FilterOperator,
        initial_query: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.restore_editing_original();
        let field_label = self
            .fields
            .iter()
            .find(|f| f.key.as_ref() == field_key)
            .map(|f| f.label.clone())
            .unwrap_or_else(|| SharedString::from(field_key.to_owned()));
        let field: SharedString = field_key.to_owned().into();
        self.draft = if operator.is_multi() {
            FilterDraft::MultiValue {
                field,
                field_label,
                operator,
                pending: SmallVec::new(),
            }
        } else {
            FilterDraft::SingleValue {
                field,
                field_label,
                operator,
            }
        };
        self.set_query(initial_query.into(), cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.open = true;
        self.invalidate_facet_cache();
        self.notify_facet_observer(cx);
        self.focus_input(window, cx);
        cx.notify();
    }

    /// Seeds initial [`FilterClause`]s.
    pub fn initial_clauses(mut self, clauses: Vec<FilterClause>) -> Self {
        self.clauses = clauses;
        self
    }

    /// Returns the currently committed [`FilterClause`]s.
    pub fn clauses(&self) -> &[FilterClause] {
        &self.clauses
    }

    fn invalidate_facet_cache(&self) {
        *self.cached_facets.borrow_mut() = None;
    }

    fn field_allows_regex(&self, field_key: &str) -> bool {
        self.fields
            .iter()
            .find(|f| f.key.as_ref() == field_key)
            .is_some_and(|f| f.operators.contains(&FilterOperator::Regex))
    }

    /// Resolves `(field_key, effective_operator, effective_query, via_slash_regex, pending)`
    /// for the current value-step draft, transparently promoting `/regex/` input to `Regex`.
    fn effective_value_context(
        &self,
    ) -> Option<(&str, FilterOperator, &str, bool, &[SharedString])> {
        match &self.draft {
            FilterDraft::SingleValue {
                field, operator, ..
            } => {
                if self.slash_regex_shortcut
                    && !operator.is_pattern()
                    && self.field_allows_regex(field.as_ref())
                    && let Some(body) = parse_slash_regex(&self.query)
                {
                    return Some((field.as_ref(), FilterOperator::Regex, body, true, &[]));
                }
                Some((field.as_ref(), *operator, self.query.trim(), false, &[]))
            }
            FilterDraft::MultiValue {
                field,
                operator,
                pending,
                ..
            } => {
                if self.slash_regex_shortcut
                    && pending.is_empty()
                    && self.field_allows_regex(field.as_ref())
                    && let Some(body) = parse_slash_regex(&self.query)
                {
                    return Some((field.as_ref(), FilterOperator::Regex, body, true, &[]));
                }
                Some((
                    field.as_ref(),
                    *operator,
                    self.query.trim(),
                    false,
                    pending.as_slice(),
                ))
            }
            _ => None,
        }
    }

    fn notify_facet_observer(&mut self, cx: &mut Context<Self>) {
        let Some(observer) = self.on_facet_request.clone() else {
            return;
        };
        if !self.open {
            self.last_notified_request = None;
            return;
        }
        let Some((field, operator, query, via_slash_regex, _)) = self.effective_value_context()
        else {
            self.last_notified_request = None;
            return;
        };
        let req = FilterFacetRequest {
            clauses: self.clauses.clone(),
            field: SharedString::from(field.to_owned()),
            operator,
            raw_query: self.query.clone(),
            query: query.to_owned(),
            via_slash_regex,
            preview_tab: self.preview_tab,
        };
        if self.last_notified_request.as_ref() == Some(&req) {
            return;
        }
        self.last_notified_request = Some(req.clone());
        cx.defer(move |cx| {
            observer(req, cx);
        });
    }

    /// Returns `true` if any clause matches `(field, value)` with `=` or `is one of`.
    pub fn is_narrowed_to(&self, field: &str, value: &str) -> bool {
        self.clauses.iter().any(|c| {
            c.field.as_ref() == field
                && matches!(c.operator, FilterOperator::Eq | FilterOperator::OneOf)
                && c.values.iter().any(|v| v.as_ref() == value)
        })
    }

    /// Programmatically toggles or upserts a single-value equality filter (e.g. from clicking a
    /// bar in [`BreakdownList`](super::charts::BreakdownList) to narrow the view).
    pub fn toggle_narrow(
        &mut self,
        field_key: impl Into<SharedString>,
        value: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let field_key = field_key.into();
        let value = value.into();
        if let Some(pos) = self.clauses.iter().position(|c| {
            c.field == field_key
                && c.operator == FilterOperator::Eq
                && c.values.len() == 1
                && c.values[0] == value
        }) {
            self.clauses.remove(pos);
        } else {
            let field_label = self
                .fields
                .iter()
                .find(|f| f.key == field_key)
                .map(|f| f.label.clone())
                .unwrap_or_else(|| field_key.clone());
            self.clauses.retain(|c| c.field != field_key);
            self.clauses.push(FilterClause {
                field: field_key,
                field_label,
                operator: FilterOperator::Eq,
                values: smallvec::smallvec![value],
            });
        }
        self.invalidate_facet_cache();
        cx.emit(FilterBarEvent::Change(self.clauses.clone()));
        cx.notify();
    }

    /// Replaces or inserts a clause for `field_key`.
    pub fn upsert_clause(
        &mut self,
        field_key: impl Into<SharedString>,
        operator: FilterOperator,
        values: impl IntoIterator<Item = SharedString>,
        cx: &mut Context<Self>,
    ) {
        let field_key = field_key.into();
        let values: SmallVec<[SharedString; 4]> = values.into_iter().collect();
        if values.is_empty() {
            return;
        }
        let field_label = self
            .fields
            .iter()
            .find(|f| f.key == field_key)
            .map(|f| f.label.clone())
            .unwrap_or_else(|| field_key.clone());
        self.clauses.retain(|c| c.field != field_key);
        self.clauses.push(FilterClause {
            field: field_key,
            field_label,
            operator,
            values,
        });
        self.invalidate_facet_cache();
        cx.emit(FilterBarEvent::Change(self.clauses.clone()));
        cx.notify();
    }

    /// Removes the clause at `index`.
    pub fn remove_clause(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.clauses.len() {
            self.clauses.remove(index);
            if let Some((orig_idx, _)) = &mut self.editing_original
                && index < *orig_idx
            {
                *orig_idx = orig_idx.saturating_sub(1);
            }
            self.invalidate_facet_cache();
            cx.emit(FilterBarEvent::Change(self.clauses.clone()));
            cx.notify();
        }
    }

    /// Clears all committed clauses and any in-progress draft.
    pub fn clear_all(&mut self, cx: &mut Context<Self>) {
        let changed = !self.clauses.is_empty() || self.editing_original.is_some();
        self.clauses.clear();
        self.editing_original = None;
        self.draft = FilterDraft::Field;
        self.clear_query(cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.open = false;
        self.last_notified_request = None;
        self.invalidate_facet_cache();
        if changed {
            cx.emit(FilterBarEvent::Change(self.clauses.clone()));
        }
        cx.notify();
    }

    /// Restores any in-progress edit back into `self.clauses` without emitting `Change`.
    fn restore_editing_original(&mut self) -> bool {
        if let Some((orig_idx, orig_clause)) = self.editing_original.take() {
            let insert_at = orig_idx.min(self.clauses.len());
            self.clauses.insert(insert_at, orig_clause);
            true
        } else {
            false
        }
    }

    fn open_menu_preserving_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.open;
        self.open = true;
        if !was_open {
            self.highlighted = 0;
            self.invalidate_facet_cache();
            self.notify_facet_observer(cx);
        }
        self.focus_input(window, cx);
        if !was_open {
            cx.notify();
        }
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        let restored = self.restore_editing_original();
        if restored {
            self.draft = FilterDraft::Field;
            self.clear_query(cx);
            self.preview_tab = FilterPreviewTab::Matched;
            self.highlighted = 0;
        }
        if self.open || restored {
            self.open = false;
            self.last_notified_request = None;
            self.invalidate_facet_cache();
            cx.notify();
        }
    }

    fn edit_clause_operator(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.restore_editing_original();
        if index >= self.clauses.len() {
            return;
        }
        let clause = self.clauses.remove(index);
        self.draft = FilterDraft::Operator {
            field: clause.field.clone(),
            field_label: clause.field_label.clone(),
        };
        self.editing_original = Some((index, clause));
        self.clear_query(cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.open = true;
        self.invalidate_facet_cache();
        self.notify_facet_observer(cx);
        self.focus_input(window, cx);
        cx.notify();
    }

    fn edit_clause_value(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.restore_editing_original();
        if index >= self.clauses.len() {
            return;
        }
        let clause = self.clauses.remove(index);
        let initial_query = if clause.operator.is_pattern() {
            clause
                .values
                .first()
                .map(|v| v.to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        self.draft = if clause.operator.is_multi() {
            FilterDraft::MultiValue {
                field: clause.field.clone(),
                field_label: clause.field_label.clone(),
                operator: clause.operator,
                pending: clause.values.clone(),
            }
        } else {
            FilterDraft::SingleValue {
                field: clause.field.clone(),
                field_label: clause.field_label.clone(),
                operator: clause.operator,
            }
        };
        self.editing_original = Some((index, clause));
        self.set_query(initial_query, cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.open = true;
        self.invalidate_facet_cache();
        self.notify_facet_observer(cx);
        self.focus_input(window, cx);
        cx.notify();
    }

    fn matching_fields(&self) -> Vec<FilterFieldDef> {
        let q = self.query.trim();
        self.fields
            .iter()
            .filter(|f| {
                q.is_empty()
                    || contains_case_insensitive(f.label.as_ref(), q)
                    || contains_case_insensitive(f.key.as_ref(), q)
            })
            .cloned()
            .collect()
    }

    fn matching_operators(&self, field_key: &str) -> Vec<FilterOperator> {
        let ops = self
            .fields
            .iter()
            .find(|f| f.key.as_ref() == field_key)
            .map(|f| f.operators.as_slice())
            .unwrap_or(&[FilterOperator::Eq, FilterOperator::OneOf]);
        let q = self.query.trim();
        ops.iter()
            .copied()
            .filter(|op| {
                q.is_empty()
                    || contains_case_insensitive(op.label(), q)
                    || contains_case_insensitive(op.description(), q)
            })
            .collect()
    }

    /// Returns the cached [`FilterFacetResponse`] for the active value-step draft.
    fn matching_facet_response(&self) -> Rc<FilterFacetResponse> {
        let Some((field_key, effective_op, effective_query, via_slash_regex, pending)) =
            self.effective_value_context()
        else {
            return Rc::new(FilterFacetResponse::default());
        };
        if let Some(cached) = self.cached_facets.borrow().as_ref()
            && cached.field.as_ref() == field_key
            && cached.operator == effective_op
            && cached.raw_query == self.query
            && cached.preview_tab == self.preview_tab
            && cached.pending.as_slice() == pending
        {
            return cached.response.clone();
        }
        let response = if let Some(provider) = &self.facet_query_provider {
            provider(&FilterFacetQuery {
                clauses: &self.clauses,
                field: field_key,
                operator: effective_op,
                raw_query: &self.query,
                query: effective_query,
                via_slash_regex,
                pending,
                preview_tab: self.preview_tab,
            })
        } else {
            FilterFacetResponse {
                options: (self.facet_provider)(&self.clauses, field_key, effective_query),
                ..Default::default()
            }
        };
        let response = Rc::new(response);
        *self.cached_facets.borrow_mut() = Some(CachedFacets {
            field: SharedString::from(field_key.to_owned()),
            operator: effective_op,
            raw_query: self.query.clone(),
            preview_tab: self.preview_tab,
            pending: pending.iter().cloned().collect(),
            response: response.clone(),
        });
        response
    }

    /// Returns cached facet suggestions for the current draft (kept for backwards-compatible callers/tests).
    #[cfg_attr(not(test), allow(dead_code))]
    fn matching_facets(&self, _field_key: &str) -> Rc<[FilterFacetOption]> {
        Rc::from(self.matching_facet_response().options.as_slice())
    }

    fn choose_field(&mut self, field: &FilterFieldDef, cx: &mut Context<Self>) {
        self.clear_query(cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.invalidate_facet_cache();
        if field.operators.len() == 1 {
            let op = field.operators[0];
            self.draft = if op.is_multi() {
                FilterDraft::MultiValue {
                    field: field.key.clone(),
                    field_label: field.label.clone(),
                    operator: op,
                    pending: SmallVec::new(),
                }
            } else {
                FilterDraft::SingleValue {
                    field: field.key.clone(),
                    field_label: field.label.clone(),
                    operator: op,
                }
            };
        } else {
            self.draft = FilterDraft::Operator {
                field: field.key.clone(),
                field_label: field.label.clone(),
            };
        }
        self.open = true;
        self.notify_facet_observer(cx);
        cx.notify();
    }

    fn choose_operator(&mut self, op: FilterOperator, cx: &mut Context<Self>) {
        let (field, field_label) = match &self.draft {
            FilterDraft::Operator { field, field_label } => (field.clone(), field_label.clone()),
            _ => return,
        };
        let orig_same_field = self
            .editing_original
            .as_ref()
            .filter(|(_, orig)| orig.field == field)
            .map(|(_, orig)| orig);
        let carried_multi: SmallVec<[SharedString; 4]> = orig_same_field
            .filter(|orig| !orig.operator.is_pattern())
            .map(|orig| orig.values.clone())
            .unwrap_or_default();
        let initial_pattern_query = if op.is_pattern() {
            orig_same_field
                .filter(|orig| {
                    orig.values.len() == 1 && orig.values[0].as_ref() != "(none)"
                })
                .map(|orig| orig.values[0].to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        self.set_query(initial_pattern_query, cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.invalidate_facet_cache();
        self.draft = if op.is_multi() {
            FilterDraft::MultiValue {
                field,
                field_label,
                operator: op,
                pending: carried_multi,
            }
        } else {
            FilterDraft::SingleValue {
                field,
                field_label,
                operator: op,
            }
        };
        self.open = true;
        self.notify_facet_observer(cx);
        cx.notify();
    }

    fn insert_or_replace_clause(&mut self, new_clause: FilterClause) -> bool {
        let unchanged = self
            .editing_original
            .as_ref()
            .is_some_and(|(_, orig)| orig == &new_clause);
        if let Some((orig_idx, _)) = self.editing_original.take() {
            let insert_at = orig_idx.min(self.clauses.len());
            self.clauses.insert(insert_at, new_clause);
        } else if self.unique_fields
            && let Some(pos) = self.clauses.iter().position(|c| c.field == new_clause.field)
        {
            if self.clauses[pos] == new_clause {
                return false;
            }
            self.clauses[pos] = new_clause;
        } else {
            self.clauses.push(new_clause);
        }
        !unchanged
    }

    fn commit_single_value_with_op(
        &mut self,
        value: SharedString,
        op_override: Option<FilterOperator>,
        cx: &mut Context<Self>,
    ) {
        let (field, field_label, base_op) = match &self.draft {
            FilterDraft::SingleValue {
                field,
                field_label,
                operator,
            }
            | FilterDraft::MultiValue {
                field,
                field_label,
                operator,
                ..
            } => (field.clone(), field_label.clone(), *operator),
            _ => return,
        };
        let operator = op_override.unwrap_or(base_op);
        let new_clause = FilterClause {
            field,
            field_label,
            operator,
            values: smallvec::smallvec![value],
        };
        let changed = self.insert_or_replace_clause(new_clause);
        self.draft = FilterDraft::Field;
        self.clear_query(cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.last_notified_request = None;
        self.invalidate_facet_cache();
        if changed {
            cx.emit(FilterBarEvent::Change(self.clauses.clone()));
        }
        cx.notify();
    }

    fn toggle_multi_value(&mut self, value: SharedString, cx: &mut Context<Self>) {
        if let FilterDraft::MultiValue { pending, .. } = &mut self.draft {
            if let Some(pos) = pending.iter().position(|v| v == &value) {
                pending.remove(pos);
            } else {
                pending.push(value);
            }
            self.invalidate_facet_cache();
            cx.notify();
        }
    }

    fn select_all_multi(&mut self, values: Vec<SharedString>, cx: &mut Context<Self>) {
        if let FilterDraft::MultiValue { pending, .. } = &mut self.draft {
            let mut added = false;
            for v in values {
                if !pending.contains(&v) {
                    pending.push(v);
                    added = true;
                }
            }
            if added {
                self.invalidate_facet_cache();
                cx.notify();
            }
        }
    }

    fn clear_multi_pending(&mut self, cx: &mut Context<Self>) {
        if let FilterDraft::MultiValue { pending, .. } = &mut self.draft
            && !pending.is_empty()
        {
            pending.clear();
            self.invalidate_facet_cache();
            cx.notify();
        }
    }

    fn commit_multi_values(&mut self, cx: &mut Context<Self>) {
        let (field, field_label, operator, mut pending) = match &self.draft {
            FilterDraft::MultiValue {
                field,
                field_label,
                operator,
                pending,
            } => (
                field.clone(),
                field_label.clone(),
                *operator,
                pending.clone(),
            ),
            _ => return,
        };
        if pending.is_empty() {
            let response = self.matching_facet_response();
            if let Some(idx) = active_facet_index(&response.options, self.highlighted)
                && let Some(opt) = response.options.get(idx)
            {
                if let Some(op_override) = opt.target_operator {
                    self.commit_single_value_with_op(opt.value.clone(), Some(op_override), cx);
                    return;
                }
                pending.push(opt.value.clone());
            } else if !self.query.trim().is_empty() {
                pending.push(self.query.trim().to_string().into());
            } else {
                return;
            }
        }
        let new_clause = FilterClause {
            field,
            field_label,
            operator,
            values: pending,
        };
        let changed = self.insert_or_replace_clause(new_clause);
        self.draft = FilterDraft::Field;
        self.clear_query(cx);
        self.preview_tab = FilterPreviewTab::Matched;
        self.highlighted = 0;
        self.last_notified_request = None;
        self.invalidate_facet_cache();
        if changed {
            cx.emit(FilterBarEvent::Change(self.clauses.clone()));
        }
        cx.notify();
    }

    /// Steps back through pending multi-values, draft stages, or committed chips when Backspace
    /// is pressed on an empty inline input.
    fn step_back(&mut self, cx: &mut Context<Self>) {
        if !self.query.is_empty() {
            return;
        }
        match &mut self.draft {
            FilterDraft::MultiValue {
                field,
                field_label,
                pending,
                ..
            } => {
                if !pending.is_empty() {
                    pending.pop();
                } else {
                    self.draft = FilterDraft::Operator {
                        field: field.clone(),
                        field_label: field_label.clone(),
                    };
                }
                self.preview_tab = FilterPreviewTab::Matched;
                self.highlighted = 0;
                self.invalidate_facet_cache();
                self.notify_facet_observer(cx);
                cx.notify();
            }
            FilterDraft::SingleValue {
                field, field_label, ..
            } => {
                self.draft = FilterDraft::Operator {
                    field: field.clone(),
                    field_label: field_label.clone(),
                };
                self.preview_tab = FilterPreviewTab::Matched;
                self.highlighted = 0;
                self.invalidate_facet_cache();
                self.notify_facet_observer(cx);
                cx.notify();
            }
            FilterDraft::Operator { .. } => {
                self.draft = FilterDraft::Field;
                self.preview_tab = FilterPreviewTab::Matched;
                self.highlighted = 0;
                self.last_notified_request = None;
                if self.editing_original.take().is_some() {
                    self.invalidate_facet_cache();
                    cx.emit(FilterBarEvent::Change(self.clauses.clone()));
                }
                cx.notify();
            }
            FilterDraft::Field => {
                if !self.clauses.is_empty() {
                    self.clauses.pop();
                    self.invalidate_facet_cache();
                    cx.emit(FilterBarEvent::Change(self.clauses.clone()));
                    cx.notify();
                }
            }
        }
    }

    fn move_highlight(&mut self, delta: isize) {
        match &self.draft {
            FilterDraft::Field => {
                let count = self.matching_fields().len();
                if count > 0 {
                    self.highlighted =
                        ((self.highlighted as isize + delta).rem_euclid(count as isize)) as usize;
                }
            }
            FilterDraft::Operator { field, .. } => {
                let count = self.matching_operators(field.as_ref()).len();
                if count > 0 {
                    self.highlighted =
                        ((self.highlighted as isize + delta).rem_euclid(count as isize)) as usize;
                }
            }
            FilterDraft::SingleValue { .. } | FilterDraft::MultiValue { .. } => {
                let response = self.matching_facet_response();
                let options = &response.options;
                let count = options.len();
                if count == 0 {
                    return;
                }
                let start = active_facet_index(options, self.highlighted).unwrap_or(0);
                for step in 1..=count {
                    let candidate = ((start as isize + delta * step as isize)
                        .rem_euclid(count as isize)) as usize;
                    if !options[candidate].disabled {
                        self.highlighted = candidate;
                        self.scroll_handle
                            .scroll_to_item(self.highlighted, ScrollStrategy::Nearest);
                        return;
                    }
                }
            }
        }
    }

    /// How far the draft clause has got: field, operator, then value.
    fn draft_step(&self) -> u8 {
        match self.draft {
            FilterDraft::Field => 0,
            FilterDraft::Operator { .. } => 1,
            FilterDraft::SingleValue { .. } | FilterDraft::MultiValue { .. } => 2,
        }
    }

    /// Intercepts FilterBar-level navigation and completion keys while letting the embedded
    /// [`InputState`] handle all native text editing (caret movement, selection, clipboard,
    /// undo/redo, and IME composition).
    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.input.read(cx).has_marked_text() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform || mods.function {
            return;
        }
        if key == "tab" {
            self.handle_tab(event, window, cx);
            return;
        }
        if mods.shift {
            return;
        }
        match key {
            "escape" if self.open || !matches!(self.draft, FilterDraft::Field) || !self.query.is_empty() => {
                self.restore_editing_original();
                self.open = false;
                self.draft = FilterDraft::Field;
                self.clear_query(cx);
                self.preview_tab = FilterPreviewTab::Matched;
                self.highlighted = 0;
                self.last_notified_request = None;
                self.invalidate_facet_cache();
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            "down" => {
                self.open = true;
                self.move_highlight(1);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            "up" => {
                self.open = true;
                self.move_highlight(-1);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }
            "space"
                if self.query.is_empty()
                    && matches!(self.draft, FilterDraft::MultiValue { .. }) =>
            {
                let response = self.matching_facet_response();
                if let Some(idx) = active_facet_index(&response.options, self.highlighted)
                    && let Some(opt) = response.options.get(idx)
                {
                    self.toggle_multi_value(opt.value.clone(), cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }
            // Fallbacks when `bind_input_keys` has not been registered.
            "backspace" if self.query.is_empty() => {
                self.step_back(cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            "enter" => {
                self.commit_step(cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    /// Enter: completes the draft's current step (picks the highlighted
    /// field, operator or value; commits a multi-value clause).
    fn commit_step(&mut self, cx: &mut Context<Self>) {
        match &self.draft {
            FilterDraft::Field => {
                let fields = self.matching_fields();
                if let Some(field) = fields.get(self.highlighted) {
                    self.choose_field(field, cx);
                }
            }
            FilterDraft::Operator { field, .. } => {
                let ops = self.matching_operators(field.as_ref());
                if let Some(&op) = ops.get(self.highlighted) {
                    self.choose_operator(op, cx);
                }
            }
            FilterDraft::SingleValue { .. } | FilterDraft::MultiValue { .. } => {
                let Some((_, effective_op, effective_query, via_slash_regex, _)) =
                    self.effective_value_context()
                else {
                    return;
                };
                let effective_query_owned = effective_query.to_owned();
                let response = self.matching_facet_response();
                if response.error.is_some() {
                    return;
                }
                let is_multi_mode =
                    matches!(self.draft, FilterDraft::MultiValue { .. }) && !via_slash_regex;
                if is_multi_mode {
                    self.commit_multi_values(cx);
                } else if let Some(idx) = active_facet_index(&response.options, self.highlighted)
                    && let Some(opt) = response.options.get(idx)
                {
                    let op_override = opt
                        .target_operator
                        .or(via_slash_regex.then_some(FilterOperator::Regex));
                    self.commit_single_value_with_op(opt.value.clone(), op_override, cx);
                } else if !effective_query_owned.is_empty() && !effective_op.is_pattern() {
                    self.commit_single_value_with_op(effective_query_owned.into(), None, cx);
                }
            }
        }
    }

    /// Tab completes the draft's current step as Enter does, and then moves
    /// focus on, except when that step started the next one of a clause in
    /// progress (field -> operator -> value): then focus stays so the user
    /// can finish the clause, as Tab completion does in a shell. A Tab with
    /// nothing typed and no draft just moves on, so tabbing through the bar
    /// doesn't pick a field.
    fn handle_tab(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        let writing = self.draft_step() > 0 || !self.query.is_empty();
        if mods.shift || !writing {
            self.close_menu(cx);
            return;
        }
        let before = self.draft_step();
        self.commit_step(cx);
        if self.draft_step() > before {
            window.prevent_default();
            cx.stop_propagation();
        } else {
            self.close_menu(cx);
        }
    }
}

/// Structured faceted filter bar supporting single-value (`=`), multi-value (`is one of`),
/// live facet hit counts, and keyboard-first editing.
#[derive(IntoElement)]
pub struct FilterBar {
    id: ElementId,
    state: Entity<FilterBarState>,
    style: StyleRefinement,
}

/// Convenience constructor for [`FilterBar::new`].
pub fn filter_bar(id: impl Into<ElementId>, state: &Entity<FilterBarState>) -> FilterBar {
    FilterBar::new(id, state)
}

#[derive(Clone)]
struct TooltipValue {
    label: SharedString,
    /// Raw wire ID shown muted beneath `label` when it differs meaningfully from `label`.
    raw: Option<SharedString>,
}

/// Rich multi-line hover tooltip showing full untruncated filter clause values.
struct FilterClauseTooltip {
    field_label: SharedString,
    operator_label: &'static str,
    values: SmallVec<[TooltipValue; 4]>,
    monospace: bool,
}

impl crate::Render for FilterClauseTooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.tooltip_bg;
        let fg = theme.tooltip_foreground;
        let border = theme.tooltip_border;
        let mono = self
            .monospace
            .then(|| theme.mono_font_family.clone())
            .flatten();
        let multi = self.values.len() > 1;
        let header = if multi {
            format!(
                "{} {} ({})",
                self.field_label,
                self.operator_label,
                self.values.len()
            )
        } else {
            format!("{} {}", self.field_label, self.operator_label)
        };
        let extra = self.values.len().saturating_sub(TOOLTIP_MAX_LISTED_VALUES);

        let mut list = div().flex().flex_col().gap(px(4.));
        for val in self.values.iter().take(TOOLTIP_MAX_LISTED_VALUES) {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg)
                            .font_features(tabular_numerals())
                            .when_some(mono.clone(), |el, f| el.font_family(f))
                            .when(multi, |el| {
                                el.child(
                                    div()
                                        .w(px(4.))
                                        .h(px(4.))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .bg(fg.opacity(0.55)),
                                )
                            })
                            .child(val.label.clone()),
                    )
                    .when_some(val.raw.clone(), |el, raw| {
                        el.child(
                            div()
                                .when(multi, |d| d.pl(px(10.)))
                                .text_size(px(10.5))
                                .text_color(fg.opacity(0.6))
                                .font_features(tabular_numerals())
                                .child(raw),
                        )
                    }),
            );
        }
        if extra > 0 {
            list = list.child(
                div()
                    .text_size(px(11.))
                    .text_color(fg.opacity(0.7))
                    .child(format!("+{extra} more")),
            );
        }

        div()
            .max_w(px(420.))
            .px(px(10.))
            .py(px(7.))
            .rounded(theme.radius_md)
            .bg(bg)
            .text_color(fg)
            .border_1()
            .border_color(border)
            .when(theme.elevation_shadows, |el| el.shadow_md())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(fg.opacity(0.7))
                    .child(header),
            )
            .child(list)
            .child(
                div()
                    .pt(px(2.))
                    .text_size(px(10.5))
                    .text_color(fg.opacity(0.55))
                    .child("Click to edit"),
            )
    }
}

impl FilterBar {
    /// Creates a new [`FilterBar`] bound to `state`.
    pub fn new(id: impl Into<ElementId>, state: &Entity<FilterBarState>) -> Self {
        Self {
            id: id.into(),
            state: state.clone(),
            style: StyleRefinement::default(),
        }
    }

    fn render_committed_chip(
        &self,
        idx: usize,
        clause: &FilterClause,
        value_label: Option<&ValueLabelFormatter>,
        theme: &Theme,
    ) -> impl IntoElement {
        let hover_bg = theme.surface_hover;
        let state_op = self.state.clone();
        let state_val = self.state.clone();
        let state_rm = self.state.clone();
        let is_regex = clause.operator == FilterOperator::Regex;
        let is_pattern = clause.operator.is_pattern();
        let mono = is_regex.then(|| theme.mono_font_family.clone()).flatten();

        let labels: SmallVec<[SharedString; 4]> = clause
            .values
            .iter()
            .map(|v| {
                if is_regex {
                    SharedString::from(format!("/{v}/"))
                } else if is_pattern {
                    v.clone()
                } else {
                    format_value_label(value_label, clause.field.as_ref(), v)
                }
            })
            .collect();
        let (primary_val, extra_count) = display_value_parts(&labels);
        let val_max_w = if extra_count.is_some() {
            MAX_MULTI_VALUE_WIDTH
        } else {
            MAX_SINGLE_VALUE_WIDTH
        };
        let tip_values: SmallVec<[TooltipValue; 4]> = clause
            .values
            .iter()
            .zip(labels.iter())
            .map(|(raw, label)| TooltipValue {
                label: label.clone(),
                raw: (!is_pattern && !label.eq_ignore_ascii_case(raw.as_ref()))
                    .then(|| raw.clone()),
            })
            .collect();
        let needs_tooltip = labels.len() > 1
            || labels
                .first()
                .is_some_and(|v| v.chars().count() > VALUE_TOOLTIP_MIN_CHARS)
            || tip_values.iter().any(|v| v.raw.is_some());
        let tip_field = clause.field_label.clone();
        let tip_op = clause.operator.label();

        let val_el = div()
            .id(("clause-val", idx))
            .min_w_0()
            .px(px(7.))
            .h_full()
            .flex()
            .items_center()
            .gap(px(5.))
            .overflow_hidden()
            .cursor_pointer()
            .when(is_regex, |el| el.bg(theme.primary_soft.opacity(0.55)))
            .hover(move |s| s.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_: &ClickEvent, window, cx| {
                cx.stop_propagation();
                state_val.update(cx, |s, cx| s.edit_clause_value(idx, window, cx));
            })
            .child(
                div()
                    .min_w_0()
                    .max_w(px(val_max_w))
                    .truncate()
                    .whitespace_nowrap()
                    .font_weight(if is_regex {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .text_color(if is_regex {
                        theme.primary_soft_foreground
                    } else {
                        theme.foreground
                    })
                    .when_some(mono, |el, f| el.font_family(f))
                    .child(primary_val),
            )
            .when_some(extra_count, |el, extra| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded_full()
                        .bg(theme.primary_soft)
                        .text_size(px(10.5))
                        .line_height(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.primary_soft_foreground)
                        .font_features(tabular_numerals())
                        .whitespace_nowrap()
                        .child(format!("+{extra}")),
                )
            })
            .when(needs_tooltip, |el| {
                el.tooltip(move |_window, cx| {
                    let field_label = tip_field.clone();
                    let values = tip_values.clone();
                    cx.new(|_| FilterClauseTooltip {
                        field_label,
                        operator_label: tip_op,
                        values,
                        monospace: is_regex,
                    })
                    .into()
                })
            });

        let chip_border = if is_regex {
            theme.ring.opacity(0.45)
        } else {
            theme.border
        };
        let sep_color = if is_regex {
            theme.ring.opacity(0.28)
        } else {
            theme.border
        };

        div()
            .id(("clause", idx))
            .max_w_full()
            .min_w_0()
            .flex()
            .items_center()
            .h(px(26.))
            .rounded(theme.radius_md)
            .bg(theme.surface_muted)
            .border_1()
            .border_color(chip_border)
            .overflow_hidden()
            .text_size(px(12.))
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(MAX_FIELD_LABEL_WIDTH))
                    .px(px(7.))
                    .h_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .whitespace_nowrap()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.muted_foreground)
                            .child(clause.field_label.clone()),
                    ),
            )
            .child(div().w(px(1.)).h_full().flex_shrink_0().bg(sep_color))
            .child(
                div()
                    .id(("clause-op", idx))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .px(px(7.))
                    .h_full()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(is_regex, |el| {
                        el.font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.primary_soft_foreground)
                    })
                    .when(!is_regex, |el| el.text_color(theme.muted_foreground))
                    .hover(move |s| s.bg(hover_bg))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        state_op.update(cx, |s, cx| s.edit_clause_operator(idx, window, cx));
                    })
                    .child(clause.operator.label()),
            )
            .child(div().w(px(1.)).h_full().flex_shrink_0().bg(sep_color))
            .child(val_el)
            .child(div().w(px(1.)).h_full().flex_shrink_0().bg(sep_color))
            .child(
                div()
                    .id(("clause-rm", idx))
                    .flex_shrink_0()
                    .px(px(5.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .tooltip(|window, cx| Tooltip::text("Remove filter", window, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        state_rm.update(cx, |s, cx| s.remove_clause(idx, cx));
                    })
                    .child(
                        Icon::new(LucideIcon::X)
                            .size(IconSize::Xs)
                            .color(theme.muted_foreground),
                    ),
            )
    }

    fn render_draft_chip(
        draft: &FilterDraft,
        effective_operator: Option<FilterOperator>,
        via_slash_regex: bool,
        value_label: Option<&ValueLabelFormatter>,
        theme: &Theme,
    ) -> Option<AnyElement> {
        let (field_label, operator, pending_parts) = match draft {
            FilterDraft::Field => return None,
            FilterDraft::Operator { field_label, .. } => (field_label.clone(), None, None),
            FilterDraft::SingleValue {
                field_label,
                operator,
                ..
            } => (
                field_label.clone(),
                Some(effective_operator.unwrap_or(*operator)),
                None,
            ),
            FilterDraft::MultiValue {
                field,
                field_label,
                operator,
                pending,
            } => {
                let parts = if pending.is_empty() || via_slash_regex {
                    None
                } else {
                    let labels: SmallVec<[SharedString; 4]> = pending
                        .iter()
                        .map(|v| format_value_label(value_label, field.as_ref(), v))
                        .collect();
                    Some(display_value_parts(&labels))
                };
                (
                    field_label.clone(),
                    Some(effective_operator.unwrap_or(*operator)),
                    parts,
                )
            }
        };

        let sep = || div().w(px(1.)).h_full().flex_shrink_0().bg(theme.ring.opacity(0.3));
        Some(
            div()
                .max_w_full()
                .min_w_0()
                .flex()
                .items_center()
                .h(px(26.))
                .rounded(theme.radius_md)
                .bg(theme.primary_soft)
                .border_1()
                .border_color(theme.ring.opacity(0.45))
                .overflow_hidden()
                .text_size(px(12.))
                .child(
                    div()
                        .flex_shrink_0()
                        .max_w(px(MAX_FIELD_LABEL_WIDTH))
                        .px(px(8.))
                        .h_full()
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .whitespace_nowrap()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.primary_soft_foreground)
                                .child(field_label),
                        ),
                )
                .when_some(operator, |el, op| {
                    el.child(sep()).child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .px(px(8.))
                            .h_full()
                            .flex()
                            .items_center()
                            .font_weight(if op == FilterOperator::Regex {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(theme.primary_soft_foreground)
                            .child(op.label()),
                    )
                })
                .when_some(pending_parts, |el, (primary, extra_count)| {
                    let max_w = if extra_count.is_some() {
                        MAX_MULTI_VALUE_WIDTH
                    } else {
                        MAX_SINGLE_VALUE_WIDTH
                    };
                    el.child(sep()).child(
                        div()
                            .min_w_0()
                            .px(px(8.))
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .overflow_hidden()
                            .child(
                                div()
                                    .min_w_0()
                                    .max_w(px(max_w))
                                    .truncate()
                                    .whitespace_nowrap()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child(primary),
                            )
                            .when_some(extra_count, |el, extra| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .px(px(5.))
                                        .py(px(1.))
                                        .rounded_full()
                                        .bg(theme.primary.opacity(0.2))
                                        .text_size(px(10.5))
                                        .line_height(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.primary_soft_foreground)
                                        .font_features(tabular_numerals())
                                        .whitespace_nowrap()
                                        .child(format!("+{extra}")),
                                )
                            }),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_inline_input(
        input: &Entity<InputState>,
        effective_operator: Option<FilterOperator>,
        theme: &Theme,
    ) -> impl IntoElement {
        let is_regex = effective_operator == Some(FilterOperator::Regex);
        let mono = is_regex.then(|| theme.mono_font_family.clone()).flatten();
        div()
            .flex_1()
            .min_w(px(120.))
            .max_w_full()
            .child(
                Input::new(input)
                    .border_0()
                    .border_color(transparent_black())
                    .shadow_none()
                    .bg(transparent_black())
                    .h(px(24.))
                    .when_some(mono, |el, f| el.font_family(f)),
            )
    }

    fn render_empty_notice(message: Option<&SharedString>, theme: &Theme) -> impl IntoElement {
        let text = message
            .cloned()
            .unwrap_or_else(|| SharedString::from("No matching values"));
        div()
            .px(px(10.))
            .py(px(8.))
            .text_size(px(12.5))
            .text_color(theme.muted_foreground)
            .child(text)
    }

    fn render_highlighted_label(
        label: &SharedString,
        highlights: &[Range<usize>],
        monospace: bool,
        text_color: crate::Hsla,
        font_weight: FontWeight,
        theme: &Theme,
    ) -> AnyElement {
        let mono = monospace
            .then(|| theme.mono_font_family.clone())
            .flatten();
        let spans = sanitize_highlights(label.as_ref(), highlights);
        let base = div()
            .flex_1()
            .min_w_0()
            .font_weight(font_weight)
            .text_color(text_color)
            .when_some(mono, |el, f| el.font_family(f).text_size(px(12.5)))
            .truncate()
            .whitespace_nowrap();
        if spans.is_empty() {
            base.child(label.clone()).into_any_element()
        } else {
            let hl_style = HighlightStyle {
                background_color: Some(theme.primary.opacity(0.24)),
                color: Some(theme.foreground),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            };
            let styled = StyledText::new(label.clone())
                .with_highlights(spans.into_iter().map(|r| (r, hl_style)));
            base.child(styled).into_any_element()
        }
    }

    fn render_single_facet_row(
        idx: usize,
        opt: &FilterFacetOption,
        active: bool,
        state: Entity<FilterBarState>,
        theme: &Theme,
    ) -> impl IntoElement + use<> {
        let hover_bg = theme.surface_hover;
        let val = opt.value.clone();
        let target_op = opt.target_operator;
        let disabled = opt.disabled;

        let right_text: Option<SharedString> = opt
            .detail
            .clone()
            .or_else(|| opt.count.map(|c| SharedString::from(format_count(c))));
        let right_color = if opt.warning_detail {
            theme.warning
        } else {
            theme.muted_foreground
        };

        let (left_el, tip_text): (AnyElement, Option<SharedString>) = if let (
            Some(prefix),
            Some(pill),
        ) = (&opt.action_prefix, &opt.code_pill)
        {
            let mono = theme.mono_font_family.clone();
            let pill_bg = if active {
                theme.popover.opacity(0.8)
            } else {
                theme.surface_muted
            };
            let pill_border = if active {
                theme.ring.opacity(0.35)
            } else {
                theme.border
            };
            let el = div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .overflow_hidden()
                .child(
                    div()
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            theme.primary_soft_foreground
                        } else {
                            theme.foreground
                        })
                        .child(prefix.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .px(px(6.))
                        .py(px(1.5))
                        .rounded(theme.radius_sm)
                        .bg(pill_bg)
                        .border_1()
                        .border_color(pill_border)
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .when_some(mono, |d, f| d.font_family(f))
                        .truncate()
                        .whitespace_nowrap()
                        .child(pill.clone()),
                )
                .into_any_element();
            let tip = (pill.chars().count() > PILL_TOOLTIP_MIN_CHARS).then(|| pill.clone());
            (el, tip)
        } else {
            let fg = if disabled {
                theme.muted_foreground
            } else if active {
                theme.primary_soft_foreground
            } else {
                theme.foreground
            };
            let weight = if disabled {
                FontWeight::NORMAL
            } else if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            };
            let el = Self::render_highlighted_label(
                &opt.label,
                &opt.highlights,
                opt.monospace,
                fg,
                weight,
                theme,
            );
            let tip =
                (opt.label.chars().count() > FACET_TOOLTIP_MIN_CHARS).then(|| opt.label.clone());
            (el, tip)
        };

        div()
            .id(("opt-val", idx))
            .w_full()
            .h(px(32.))
            .px(px(10.))
            .rounded(theme.radius_md)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .text_size(px(13.))
            .when(disabled, |el| el.opacity(0.82).cursor_default())
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .when(active, |d| d.bg(theme.primary_soft))
                    .when(!active, |d| d.hover(move |s| s.bg(hover_bg)))
                    .on_click(move |_: &ClickEvent, _, cx| {
                        state.update(cx, |s, cx| {
                            s.commit_single_value_with_op(val.clone(), target_op, cx);
                        });
                    })
            })
            .when_some(tip_text, |el, tip| {
                el.tooltip(move |window, cx| Tooltip::text(tip.clone(), window, cx))
            })
            .child(left_el)
            .when_some(right_text, |el, text| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_size(px(11.5))
                        .font_features(tabular_numerals())
                        .text_color(right_color)
                        .child(text),
                )
            })
    }

    fn render_multi_facet_row(
        idx: usize,
        opt: &FilterFacetOption,
        active: bool,
        checked: bool,
        state: Entity<FilterBarState>,
        theme: &Theme,
    ) -> impl IntoElement + use<> {
        let hover_bg = theme.surface_hover;
        let val = opt.value.clone();
        let long_label = opt.label.chars().count() > FACET_TOOLTIP_MIN_CHARS;
        let tip_text = opt.label.clone();
        let checkbox_box = div()
            .w(px(16.))
            .h(px(16.))
            .flex_shrink_0()
            .rounded(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .when(checked, |el| {
                el.bg(theme.primary)
                    .border_color(theme.primary)
                    .child(
                        Icon::new(LucideIcon::Check)
                            .size(IconSize::Xs)
                            .color(theme.primary_foreground),
                    )
            })
            .when(!checked, |el| {
                el.bg(theme.surface).border_color(theme.input_border)
            });

        let fg = if active {
            theme.primary_soft_foreground
        } else {
            theme.foreground
        };
        let weight = if checked || active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        };
        let label_el = Self::render_highlighted_label(
            &opt.label,
            &opt.highlights,
            opt.monospace,
            fg,
            weight,
            theme,
        );

        div()
            .id(("opt-mval", idx))
            .w_full()
            .h(px(32.))
            .px(px(10.))
            .rounded(theme.radius_md)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .cursor_pointer()
            .text_size(px(13.))
            .when(active, |el| el.bg(theme.primary_soft))
            .when(!active, |el| el.hover(move |s| s.bg(hover_bg)))
            .when(long_label, |el| {
                el.tooltip(move |window, cx| Tooltip::text(tip_text.clone(), window, cx))
            })
            .on_click(move |_: &ClickEvent, _, cx| {
                state.update(cx, |s, cx| {
                    s.toggle_multi_value(val.clone(), cx);
                });
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(checkbox_box)
                    .child(label_el),
            )
            .when_some(opt.count, |el, count| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_size(px(12.))
                        .font_features(tabular_numerals())
                        .text_color(theme.muted_foreground)
                        .child(format_count(count)),
                )
            })
    }

    fn render_footer_hints(segments: &[FilterHintSegment], theme: &Theme) -> AnyElement {
        let mono = theme.mono_font_family.clone();
        let mut row = div()
            .mt(px(4.))
            .pt(px(6.))
            .px(px(8.))
            .pb(px(2.))
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(3.))
            .text_size(px(11.5))
            .text_color(theme.muted_foreground);
        for seg in segments {
            match seg {
                FilterHintSegment::Text(text) => {
                    row = row.child(div().child(text.clone()));
                }
                FilterHintSegment::Code(code) => {
                    row = row.child(
                        div()
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(theme.surface_muted)
                            .border_1()
                            .border_color(theme.border)
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .text_color(theme.foreground)
                            .when_some(mono.clone(), |d, f| d.font_family(f))
                            .child(code.clone()),
                    );
                }
            }
        }
        row.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_popover(
        &self,
        draft: &FilterDraft,
        effective_operator: Option<FilterOperator>,
        via_slash_regex: bool,
        preview_tab: FilterPreviewTab,
        highlighted: usize,
        field_options: &[FilterFieldDef],
        operator_options: &[FilterOperator],
        facet_response: &Rc<FilterFacetResponse>,
        scroll_handle: &UniformListScrollHandle,
        theme: &std::sync::Arc<Theme>,
    ) -> AnyElement {
        let hover_bg = theme.surface_hover;
        let state_out = self.state.clone();
        let is_multi_mode =
            matches!(draft, FilterDraft::MultiValue { .. }) && !via_slash_regex;
        let is_preview = facet_response.preview.is_some()
            || effective_operator.is_some_and(FilterOperator::is_pattern);
        let facet_options = &facet_response.options;
        let active_facet = active_facet_index(facet_options, highlighted);

        let preview_header: Option<AnyElement> = facet_response.preview.as_ref().map(|summary| {
            let state_m = self.state.clone();
            let state_u = self.state.clone();
            let matched_active = preview_tab == FilterPreviewTab::Matched;
            let unmatched_active = preview_tab == FilterPreviewTab::Unmatched;
            let matched_lbl = match summary.matched_count {
                Some(n) => format!("Matched ({})", format_count(n)),
                None => "Matched".to_string(),
            };
            let unmatched_lbl = match summary.unmatched_count {
                Some(n) => format!("Unmatched ({})", format_count(n)),
                None => "Unmatched".to_string(),
            };
            div()
                .pb(px(6.))
                .mb(px(4.))
                .px(px(4.))
                .border_b_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .id("preview-tab-matched")
                                .px(px(9.))
                                .py(px(3.))
                                .rounded(theme.radius_md)
                                .border_1()
                                .text_size(px(12.))
                                .font_features(tabular_numerals())
                                .cursor_pointer()
                                .when(matched_active, |el| {
                                    el.bg(theme.primary_soft)
                                        .border_color(theme.ring.opacity(0.55))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.primary_soft_foreground)
                                })
                                .when(!matched_active, |el| {
                                    el.border_color(crate::transparent_black())
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.muted_foreground)
                                        .hover(move |s| s.bg(hover_bg))
                                })
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    state_m.update(cx, |s, cx| {
                                        s.set_preview_tab(FilterPreviewTab::Matched, cx);
                                    });
                                })
                                .child(matched_lbl),
                        )
                        .child(
                            div()
                                .id("preview-tab-unmatched")
                                .px(px(9.))
                                .py(px(3.))
                                .rounded(theme.radius_md)
                                .border_1()
                                .text_size(px(12.))
                                .font_features(tabular_numerals())
                                .cursor_pointer()
                                .when(unmatched_active, |el| {
                                    el.bg(theme.primary_soft)
                                        .border_color(theme.ring.opacity(0.55))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.primary_soft_foreground)
                                })
                                .when(!unmatched_active, |el| {
                                    el.border_color(crate::transparent_black())
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.muted_foreground)
                                        .hover(move |s| s.bg(hover_bg))
                                })
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    state_u.update(cx, |s, cx| {
                                        s.set_preview_tab(FilterPreviewTab::Unmatched, cx);
                                    });
                                })
                                .child(unmatched_lbl),
                        ),
                )
                .when(facet_response.loading, |el| {
                    el.child(Spinner::new().size(IconSize::Xs))
                })
                .into_any_element()
        });

        let header_row: Option<AnyElement> = if preview_header.is_some() {
            preview_header
        } else if is_multi_mode {
            let select_all = facet_response.select_all_values.clone();
            let state_all = self.state.clone();
            Some(
                div()
                    .px(px(10.))
                    .pt(px(4.))
                    .pb(px(6.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.muted_foreground)
                            .child("Choose any values, then Enter"),
                    )
                    .when(!select_all.is_empty(), |el| {
                        let count = select_all.len();
                        el.child(
                            div()
                                .id("multi-select-all")
                                .flex_shrink_0()
                                .px(px(6.))
                                .py(px(1.5))
                                .rounded(theme.radius_sm)
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.primary)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    state_all.update(cx, |s, cx| {
                                        s.select_all_multi(select_all.clone(), cx);
                                    });
                                })
                                .child(format!("Select all {}", format_count(count))),
                        )
                    })
                    .into_any_element(),
            )
        } else {
            let hint: Option<SharedString> = match draft {
                FilterDraft::Field => Some("Filter by field".into()),
                FilterDraft::Operator { .. } => Some("Choose operator".into()),
                FilterDraft::SingleValue { .. } | FilterDraft::MultiValue { .. } => {
                    facet_response.header.clone()
                }
            };
            hint.map(|h| {
                div()
                    .px(px(10.))
                    .pt(px(4.))
                    .pb(px(6.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted_foreground)
                    .child(h)
                    .into_any_element()
            })
        };

        let list_body: AnyElement = match draft {
            FilterDraft::Field => {
                let mut list = div().flex().flex_col().gap(px(2.));
                for (idx, field) in field_options.iter().enumerate() {
                    let active = idx == highlighted;
                    let field_clone = field.clone();
                    let state = self.state.clone();
                    list = list.child(
                        div()
                            .id(("opt-field", idx))
                            .w_full()
                            .px(px(10.))
                            .py(px(7.))
                            .rounded(theme.radius_md)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(active, |el| el.bg(theme.primary_soft))
                            .when(!active, |el| el.hover(move |s| s.bg(hover_bg)))
                            .on_click(move |_: &ClickEvent, _, cx| {
                                state.update(cx, |s, cx| s.choose_field(&field_clone, cx));
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .whitespace_nowrap()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if active {
                                        theme.primary_soft_foreground
                                    } else {
                                        theme.foreground
                                    })
                                    .child(field.label.clone()),
                            )
                            .when_some(field.hint.clone(), |el, hint| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .whitespace_nowrap()
                                        .text_size(px(11.5))
                                        .text_color(theme.muted_foreground)
                                        .child(hint),
                                )
                            }),
                    );
                }
                div()
                    .id((self.id.clone(), "filter-field-scroll"))
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .show_scrollbar_always()
                    .child(list)
                    .into_any_element()
            }
            FilterDraft::Operator { .. } => {
                let mut list = div().flex().flex_col().gap(px(2.));
                for (idx, &op) in operator_options.iter().enumerate() {
                    let active = idx == highlighted;
                    let state = self.state.clone();
                    list = list.child(
                        div()
                            .id(("opt-op", idx))
                            .px(px(10.))
                            .py(px(7.))
                            .rounded(theme.radius_md)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(active, |el| el.bg(theme.primary_soft))
                            .when(!active, |el| el.hover(move |s| s.bg(hover_bg)))
                            .on_click(move |_: &ClickEvent, _, cx| {
                                state.update(cx, |s, cx| s.choose_operator(op, cx));
                            })
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if active {
                                        theme.primary_soft_foreground
                                    } else {
                                        theme.foreground
                                    })
                                    .child(op.label()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(theme.muted_foreground)
                                    .child(op.description()),
                            ),
                    );
                }
                list.into_any_element()
            }
            FilterDraft::SingleValue { .. } | FilterDraft::MultiValue { .. }
                if facet_response.error.is_some() =>
            {
                let err = facet_response.error.clone().unwrap_or_default();
                div()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(theme.radius_md)
                    .bg(theme.destructive_soft)
                    .border_1()
                    .border_color(theme.destructive.opacity(0.35))
                    .text_size(px(12.5))
                    .text_color(theme.destructive)
                    .child(err)
                    .into_any_element()
            }
            FilterDraft::MultiValue { pending, .. } if is_multi_mode => {
                if facet_options.is_empty() {
                    Self::render_empty_notice(facet_response.empty_message.as_ref(), theme)
                        .into_any_element()
                } else if facet_options.len() <= 10 {
                    let mut list = div().flex().flex_col().gap(px(2.));
                    for (idx, opt) in facet_options.iter().enumerate() {
                        let checked = pending.iter().any(|v| v == &opt.value);
                        list = list.child(Self::render_multi_facet_row(
                            idx,
                            opt,
                            active_facet == Some(idx),
                            checked,
                            self.state.clone(),
                            theme,
                        ));
                    }
                    list.into_any_element()
                } else {
                    let options: Rc<[FilterFacetOption]> = Rc::from(facet_options.as_slice());
                    let pending_rc: Rc<[SharedString]> = Rc::from(pending.as_slice());
                    let state = self.state.clone();
                    let theme_cloned = theme.clone();
                    uniform_list("filter-multi-vlist", options.len(), move |range, _, _| {
                        range
                            .map(|idx| {
                                let opt = &options[idx];
                                let checked = pending_rc.iter().any(|v| v == &opt.value);
                                Self::render_multi_facet_row(
                                    idx,
                                    opt,
                                    active_facet == Some(idx),
                                    checked,
                                    state.clone(),
                                    &theme_cloned,
                                )
                            })
                            .collect()
                    })
                    .track_scroll(scroll_handle)
                    .show_scrollbar_always()
                    .w_full()
                    .h(px(280.))
                    .into_any_element()
                }
            }
            FilterDraft::SingleValue { .. } | FilterDraft::MultiValue { .. } => {
                if facet_options.is_empty() {
                    Self::render_empty_notice(facet_response.empty_message.as_ref(), theme)
                        .into_any_element()
                } else if facet_options.len() <= 10 {
                    let mut list = div().flex().flex_col().gap(px(2.));
                    for (idx, opt) in facet_options.iter().enumerate() {
                        list = list.child(Self::render_single_facet_row(
                            idx,
                            opt,
                            active_facet == Some(idx),
                            self.state.clone(),
                            theme,
                        ));
                    }
                    list.into_any_element()
                } else {
                    let options: Rc<[FilterFacetOption]> = Rc::from(facet_options.as_slice());
                    let state = self.state.clone();
                    let theme_cloned = theme.clone();
                    uniform_list("filter-single-vlist", options.len(), move |range, _, _| {
                        range
                            .map(|idx| {
                                Self::render_single_facet_row(
                                    idx,
                                    &options[idx],
                                    active_facet == Some(idx),
                                    state.clone(),
                                    &theme_cloned,
                                )
                            })
                            .collect()
                    })
                    .track_scroll(scroll_handle)
                    .show_scrollbar_always()
                    .w_full()
                    .h(px(280.))
                    .into_any_element()
                }
            }
        };

        let multi_footer = match draft {
            FilterDraft::MultiValue { pending, .. } if is_multi_mode && !pending.is_empty() => {
                let state_commit = self.state.clone();
                let state_clear = self.state.clone();
                Some(
                    div()
                        .mt(px(4.))
                        .pt(px(6.))
                        .px(px(6.))
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(theme.muted_foreground)
                                        .child(format!("{} selected", pending.len())),
                                )
                                .child(
                                    div()
                                        .id("multi-clear")
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(theme.radius_sm)
                                        .text_size(px(11.5))
                                        .text_color(theme.muted_foreground)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .on_click(move |_: &ClickEvent, _, cx| {
                                            state_clear
                                                .update(cx, |s, cx| s.clear_multi_pending(cx));
                                        })
                                        .child("Clear"),
                                ),
                        )
                        .child(
                            div()
                                .id("multi-commit")
                                .px(px(10.))
                                .py(px(4.))
                                .rounded(theme.radius_md)
                                .bg(theme.primary)
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.primary_foreground)
                                .cursor_pointer()
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    state_commit.update(cx, |s, cx| s.commit_multi_values(cx));
                                })
                                .child("Apply (Enter)"),
                        ),
                )
            }
            _ => None,
        };

        let hint_footer = facet_response
            .footer
            .as_deref()
            .filter(|segs| !segs.is_empty())
            .map(|segs| Self::render_footer_hints(segs, theme));

        let (min_w, max_w) = if is_preview {
            (px(360.), px(520.))
        } else {
            (px(300.), px(480.))
        };

        let popover = div()
            .id((self.id.clone(), "filter-popover"))
            .occlude()
            .min_w(min_w)
            .max_w(max_w)
            .mt(px(6.))
            .p(px(6.))
            .rounded(theme.radius_xl)
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow_lg()
            .flex()
            .flex_col()
            // A click on a suggestion keeps focus in the bar.
            .on_mouse_down(crate::MouseButton::Left, |_, window, _| window.prevent_default())
            .on_mouse_down_out(move |_, _, cx| {
                state_out.update(cx, |s, cx| s.close_menu(cx));
            })
            .when_some(header_row, |el, header| el.child(header))
            .child(list_body)
            .when_some(multi_footer, |el, footer| el.child(footer))
            .when_some(hint_footer, |el, footer| el.child(footer))
            .with_animation(
                (self.id.clone(), "filter-pop-enter"),
                Animation::new(ANIM_FAST).with_easing(ease_out_quint()),
                |el, delta| el.opacity(delta).mt(px(2. + (1. - delta) * 6.)),
            );

        deferred(
            anchored()
                .snap_to_window_with_margin(px(8.))
                .child(popover),
        )
        .with_priority(2)
        .into_any_element()
    }
}

impl Styled for FilterBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for FilterBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (
            clauses,
            draft,
            effective_operator,
            via_slash_regex,
            preview_tab,
            input,
            open,
            highlighted,
            placeholder,
            value_label,
            focus_handle,
            scroll_handle,
            focused,
            has_content,
            field_options,
            operator_options,
            facet_response,
        ) = {
            let snap = self.state.read(cx);
            let clauses = snap.clauses.clone();
            let draft = snap.draft.clone();
            let (effective_operator, via_slash_regex) = snap
                .effective_value_context()
                .map(|(_, op, _, slash, _)| (Some(op), slash))
                .unwrap_or((None, false));
            let preview_tab = snap.preview_tab;
            let input = snap.input.clone();
            let open = snap.open;
            let highlighted = snap.highlighted;
            let placeholder = snap.placeholder.clone();
            let value_label = snap.value_label.clone();
            let focus_handle = snap.focus_handle.clone();
            let scroll_handle = snap.scroll_handle.clone();
            let input_focused = input.read(cx).focus_handle(cx).is_focused(window);
            let focused = focus_handle.is_focused(window) || input_focused;
            let has_content = !clauses.is_empty()
                || !matches!(draft, FilterDraft::Field)
                || !snap.query.is_empty();

            // Snapshot popover suggestions up front so we don't re-borrow `state`.
            let field_options = if open && matches!(draft, FilterDraft::Field) {
                snap.matching_fields()
            } else {
                Vec::new()
            };
            let operator_options = if open
                && let FilterDraft::Operator { field, .. } = &draft
            {
                snap.matching_operators(field.as_ref())
            } else {
                Vec::new()
            };
            let facet_response: Rc<FilterFacetResponse> = if open {
                match &draft {
                    FilterDraft::SingleValue { .. } | FilterDraft::MultiValue { .. } => {
                        snap.matching_facet_response()
                    }
                    _ => Rc::new(FilterFacetResponse::default()),
                }
            } else {
                Rc::new(FilterFacetResponse::default())
            };
            (
                clauses,
                draft,
                effective_operator,
                via_slash_regex,
                preview_tab,
                input,
                open,
                highlighted,
                placeholder,
                value_label,
                focus_handle,
                scroll_handle,
                focused,
                has_content,
                field_options,
                operator_options,
                facet_response,
            )
        };

        // Synchronize the active contextual placeholder onto the embedded `InputState` silently.
        let active_placeholder: SharedString = if !has_content {
            placeholder
        } else if let Some(custom) = facet_response.placeholder.as_ref() {
            custom.clone()
        } else if effective_operator == Some(FilterOperator::Regex) {
            "Type a regex pattern…".into()
        } else if effective_operator == Some(FilterOperator::Contains) {
            "Type text to match…".into()
        } else {
            SharedString::default()
        };
        if *input.read(cx).placeholder_text() != active_placeholder {
            input.update(cx, |inp, _| inp.set_placeholder_silent(active_placeholder));
        }

        let hover_bg = theme.surface_hover;
        let has_error = open && facet_response.error.is_some();
        let border_color = if has_error {
            theme.destructive
        } else if focused || open {
            theme.ring
        } else {
            theme.input_border
        };

        let mut tokens_row = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.));

        for (idx, clause) in clauses.iter().enumerate() {
            tokens_row = tokens_row.child(self.render_committed_chip(
                idx,
                clause,
                value_label.as_ref(),
                &theme,
            ));
        }
        if let Some(draft_chip) = Self::render_draft_chip(
            &draft,
            effective_operator,
            via_slash_regex,
            value_label.as_ref(),
            &theme,
        ) {
            tokens_row = tokens_row.child(draft_chip);
        }
        tokens_row = tokens_row.child(Self::render_inline_input(&input, effective_operator, &theme));

        let mut bar = div()
            .id("bar")
            .track_focus(&focus_handle.tab_stop(false))
            .on_action({
                let state = self.state.clone();
                move |_: &input_actions::Backspace, _, cx| {
                    state.update(cx, |s, cx| s.step_back(cx));
                }
            })
            .capture_key_down({
                let state = self.state.clone();
                move |event: &KeyDownEvent, window, cx| {
                    state.update(cx, |s, cx| s.handle_key_down(event, window, cx));
                }
            })
            .on_mouse_down(MouseButton::Left, {
                let state = self.state.clone();
                move |_, window, cx| {
                    state.update(cx, |s, cx| s.open_menu_preserving_caret(window, cx));
                }
            })
            .w_full()
            .min_h(px(38.))
            .px(px(12.))
            .py(px(5.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(theme.radius_xl)
            .bg(theme.input_bg)
            .border_1()
            .border_color(border_color)
            .when(theme.elevation_shadows, |el| el.shadow_xs())
            .cursor_text()
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(
                        Icon::new(LucideIcon::Funnel)
                            .size(IconSize::Sm)
                            .color(theme.muted_foreground),
                    ),
            )
            .child(tokens_row)
            .when(has_content, |el| {
                let state = self.state.clone();
                el.child(
                    div()
                        .id("clear-all")
                        .flex_shrink_0()
                        .w(px(22.))
                        .h(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme.radius_sm)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .tooltip(|window, cx| Tooltip::text("Clear all filters", window, cx))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(move |_: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            state.update(cx, |s, cx| s.clear_all(cx));
                        })
                        .child(
                            Icon::new(LucideIcon::X)
                                .size(IconSize::Xs)
                                .color(theme.muted_foreground),
                        ),
                )
            });

        crate::Refineable::refine(bar.style(), &self.style);

        let popover = open.then(|| {
            self.render_popover(
                &draft,
                effective_operator,
                via_slash_regex,
                preview_tab,
                highlighted,
                &field_options,
                &operator_options,
                &facet_response,
                &scroll_handle,
                &theme,
            )
        });

        div()
            .id(self.id)
            .relative()
            .w_full()
            .flex_shrink_0()
            .child(bar)
            .when_some(popover, |el, p| el.child(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TestAppContext, size};

    #[test]
    fn chip_value_parts_and_summary_keep_long_values_compact() {
        let short_pair = FilterClause {
            field: "provider".into(),
            field_label: "Provider".into(),
            operator: FilterOperator::OneOf,
            values: smallvec::smallvec!["OpenAI".into(), "Anthropic".into()],
        };
        assert_eq!(short_pair.values_summary(), "OpenAI, Anthropic");
        assert_eq!(
            short_pair.chip_value_parts(),
            ("OpenAI, Anthropic".into(), None)
        );
        assert!(short_pair.needs_value_tooltip());

        let uuid_pair = FilterClause {
            field: "label.virtual_key".into(),
            field_label: "virtual_key".into(),
            operator: FilterOperator::OneOf,
            values: smallvec::smallvec![
                "1d8acbc2-5644-4ade-ad5b-6a7033eee00a".into(),
                "700c0e37-d268-4db8-8ffa-83df9e63fb1f".into(),
            ],
        };
        assert_eq!(
            uuid_pair.values_summary(),
            "1d8acbc2-5644-4ade-ad5b-6a7033eee00a, +1"
        );
        assert_eq!(
            uuid_pair.chip_value_parts(),
            ("1d8acbc2-5644-4ade-ad5b-6a7033eee00a".into(), Some(1))
        );
        assert!(uuid_pair.needs_value_tooltip());

        let short_single = FilterClause {
            field: "service".into(),
            field_label: "Service".into(),
            operator: FilterOperator::Eq,
            values: smallvec::smallvec!["gateway".into()],
        };
        assert!(!short_single.needs_value_tooltip());

        let long_single = FilterClause {
            field: "label.virtual_key".into(),
            field_label: "virtual_key".into(),
            operator: FilterOperator::Eq,
            values: smallvec::smallvec!["1d8acbc2-5644-4ade-ad5b-6a7033eee00a".into()],
        };
        assert!(long_single.needs_value_tooltip());
    }

    #[crate::test]
    fn non_destructive_edit_restores_on_cancel_and_updates_in_place(cx: &mut TestAppContext) {
        cx.update(crate::components::init_components);
        let uuid_a: SharedString = "1d8acbc2-5644-4ade-ad5b-6a7033eee00a".into();
        let uuid_b: SharedString = "700c0e37-d268-4db8-8ffa-83df9e63fb1f".into();
        let uuid_c: SharedString = "9f10b8e4-1200-4c9a-9ab1-112233445566".into();
        let changes = Rc::new(std::cell::Cell::new(0usize));
        let changes_sub = changes.clone();

        let (uuid_a2, uuid_b2, uuid_c2) = (uuid_a.clone(), uuid_b.clone(), uuid_c.clone());
        let window = cx.open_window(size(px(640.), px(420.)), move |_, cx| {
            struct Host(Entity<FilterBarState>);
            impl crate::Render for Host {
                fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                    div().w(px(520.)).child(filter_bar("fb-test", &self.0))
                }
            }
            let filter = cx.new(|cx| {
                FilterBarState::new(
                    vec![
                        FilterFieldDef::new("label.virtual_key", "virtual_key").operators([
                            FilterOperator::Eq,
                            FilterOperator::OneOf,
                            FilterOperator::Neq,
                        ]),
                        FilterFieldDef::new("service", "Service"),
                    ],
                    move |_, _, _| {
                        vec![
                            FilterFacetOption::new(uuid_a2.clone(), Some(120)),
                            FilterFacetOption::new(uuid_b2.clone(), Some(42)),
                            FilterFacetOption::new(uuid_c2.clone(), Some(10)),
                        ]
                    },
                    cx,
                )
                .initial_clauses(vec![
                    FilterClause {
                        field: "label.virtual_key".into(),
                        field_label: "virtual_key".into(),
                        operator: FilterOperator::OneOf,
                        values: smallvec::smallvec![uuid_a.clone(), uuid_b.clone()],
                    },
                    FilterClause {
                        field: "service".into(),
                        field_label: "Service".into(),
                        operator: FilterOperator::Eq,
                        values: smallvec::smallvec!["gateway".into()],
                    },
                ])
            });
            cx.subscribe(&filter, move |_, _, _: &FilterBarEvent, _| {
                changes_sub.set(changes_sub.get() + 1);
            })
            .detach();
            Host(filter)
        });
        cx.run_until_parked();

        // Starting an edit and cancelling (close_menu) restores original clause at index 0 with 0 Change events.
        window
            .update(cx, |host, window, cx| {
                host.0.update(cx, |s, cx| {
                    s.edit_clause_value(0, window, cx);
                    assert_eq!(s.clauses().len(), 1);
                    s.close_menu(cx);
                    assert_eq!(s.clauses().len(), 2);
                    assert_eq!(s.clauses()[0].field.as_ref(), "label.virtual_key");
                    assert_eq!(s.clauses()[0].values.len(), 2);
                });
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(changes.get(), 0);

        // Editing value and committing adds the 3rd value in place at index 0 and emits 1 Change event.
        window
            .update(cx, |host, window, cx| {
                host.0.update(cx, |s, cx| {
                    s.edit_clause_value(0, window, cx);
                    s.toggle_multi_value(uuid_c.clone(), cx);
                    s.commit_multi_values(cx);
                    assert_eq!(s.clauses().len(), 2);
                    assert_eq!(s.clauses()[0].field.as_ref(), "label.virtual_key");
                    assert_eq!(s.clauses()[0].values.len(), 3);
                });
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(changes.get(), 1);
    }

    #[crate::test]
    fn value_label_formats_chips_and_drafts_without_mutating_wire_values(cx: &mut TestAppContext) {
        cx.update(crate::components::init_components);
        let uuid_a: SharedString = "1d8acbc2-5644-4ade-ad5b-6a7033eee00a".into();
        let uuid_b: SharedString = "700c0e37-d268-4db8-8ffa-83df9e63fb1f".into();
        let names = Rc::new(RefCell::new(std::collections::HashMap::<String, String>::new()));
        let names_fmt = names.clone();
        let names_facets = names.clone();
        let (uuid_a2, uuid_b2) = (uuid_a.clone(), uuid_b.clone());
        let (uuid_a_init, uuid_b_init) = (uuid_a.clone(), uuid_b.clone());

        let window = cx.open_window(size(px(640.), px(420.)), move |_, cx| {
            struct Host(Entity<FilterBarState>);
            impl crate::Render for Host {
                fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                    div().w(px(520.)).child(filter_bar("fb-labels", &self.0))
                }
            }
            let filter = cx.new(|cx| {
                FilterBarState::new(
                    vec![FilterFieldDef::new("label.virtual_key", "virtual_key").operators([
                        FilterOperator::Eq,
                        FilterOperator::OneOf,
                    ])],
                    move |_, _, _| {
                        let map = names_facets.borrow();
                        let opt = |id: &SharedString, n| {
                            let label = map
                                .get(id.as_ref())
                                .cloned()
                                .unwrap_or_else(|| id.to_string());
                            FilterFacetOption::new(id.clone(), Some(n)).label(label)
                        };
                        vec![opt(&uuid_a2, 80), opt(&uuid_b2, 15)]
                    },
                    cx,
                )
                .value_label(move |field, raw| {
                    if field == "label.virtual_key"
                        && let Some(display) = names_fmt.borrow().get(raw)
                    {
                        return display.clone().into();
                    }
                    raw.to_string().into()
                })
                .initial_clauses(vec![FilterClause {
                    field: "label.virtual_key".into(),
                    field_label: "virtual_key".into(),
                    operator: FilterOperator::OneOf,
                    values: smallvec::smallvec![uuid_a_init, uuid_b_init],
                }])
            });
            Host(filter)
        });
        cx.run_until_parked();

        // Populate display names asynchronously after initial render, invalidate, and re-render.
        names
            .borrow_mut()
            .insert(uuid_a.to_string(), "cursor-workstation · Alex Chen".into());
        names
            .borrow_mut()
            .insert(uuid_b.to_string(), "ci-eval-runner · Alex Chen".into());
        window
            .update(cx, |host, window, cx| {
                host.0.update(cx, |s, cx| {
                    s.invalidate_facets(cx);
                    // Raw wire values stay untouched on FilterClause even when display labels are active.
                    assert_eq!(s.clauses()[0].values.as_slice(), &[uuid_a.clone(), uuid_b.clone()]);
                    // Multi-value draft keeps raw values too while rendering display labels.
                    s.edit_clause_value(0, window, cx);
                    let facets = s.matching_facets("label.virtual_key");
                    assert_eq!(facets[0].value, uuid_a);
                    assert_eq!(facets[0].label.as_ref(), "cursor-workstation · Alex Chen");
                    s.close_menu(cx);
                    assert_eq!(s.clauses()[0].values.as_slice(), &[uuid_a.clone(), uuid_b.clone()]);
                });
            })
            .unwrap();
        cx.run_until_parked();
    }

    #[test]
    fn slash_regex_and_pattern_clause_matching_work() {
        assert_eq!(parse_slash_regex("/neon/"), Some("neon"));
        assert_eq!(parse_slash_regex(" /claude.*(sonnet|opus)/i "), Some("claude.*(sonnet|opus)"));
        assert_eq!(parse_slash_regex("google/gemini-4-neon"), None);
        assert_eq!(parse_slash_regex("//"), None);
        assert_eq!(parse_slash_regex("/   /"), None);
        assert_eq!(parse_slash_regex("/unclosed"), None);

        // Sanitize merges overlaps and rejects non-boundary UTF-8 indices without panicking.
        let utf8 = "αβγ-neon";
        assert_eq!(sanitize_highlights(utf8, &[0..1, 0..2, 6..11, 8..100]), vec![0..2, 6..11]);

        let contains = FilterClause {
            field: "model".into(),
            field_label: "Model".into(),
            operator: FilterOperator::Contains,
            values: smallvec::smallvec!["claude sonnet".into()],
        };
        assert!(contains.matches_value("claude-4-sonnet"));
        assert!(contains.matches_value("claude-sonnet-4"));
        assert!(!contains.matches_value("claude-4-opus"));

        let regex_clause = FilterClause {
            field: "model".into(),
            field_label: "Model".into(),
            operator: FilterOperator::Regex,
            values: smallvec::smallvec!["neon|opus".into()],
        };
        assert!(regex_clause.matches_value("google/gemini-4-NEON"));
        assert!(regex_clause.matches_value("claude-opus-5.5"));
        assert!(!regex_clause.matches_value("gpt-6.2-astra"));
    }

    #[crate::test]
    fn slash_regex_preview_tabs_validation_and_edit_roundtrip(cx: &mut TestAppContext) {
        cx.update(crate::components::init_components);
        let window = cx.open_window(size(px(720.), px(480.)), move |_, cx| {
            struct Host(Entity<FilterBarState>);
            impl crate::Render for Host {
                fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                    div().w(px(620.)).child(filter_bar("fb-pattern", &self.0))
                }
            }
            let filter = cx.new(|cx| {
                FilterBarState::new(
                    vec![FilterFieldDef::new("model", "Model").operators([
                        FilterOperator::Eq,
                        FilterOperator::OneOf,
                        FilterOperator::Contains,
                        FilterOperator::Regex,
                    ])],
                    |_, _, _| Vec::new(),
                    cx,
                )
                .unique_fields(true)
                .slash_regex_shortcut(true)
                .facet_query_provider(|req| {
                    let models = ["gemini-4-neon", "google/gemini-4-neon", "claude-opus-5.5"];
                    if req.operator == FilterOperator::Regex {
                        if req.query.contains('[') && !req.query.contains(']') {
                            return FilterFacetResponse {
                                error: Some("Invalid regex: unclosed character class".into()),
                                ..Default::default()
                            };
                        }
                        let re = regex::Regex::new(&format!("(?i:{})", req.query)).ok();
                        let (matched, unmatched): (Vec<&str>, Vec<&str>) = models
                            .into_iter()
                            .partition(|m| re.as_ref().is_some_and(|r| r.is_match(m)));
                        let mut options = vec![
                            FilterFacetOption::new(req.query.to_string(), None)
                                .action_pill("Match regex", format!("/{}/", req.query))
                                .detail(format!("{} matches", matched.len()))
                                .warning_detail(matched.is_empty())
                                .target_operator(FilterOperator::Regex),
                        ];
                        match req.preview_tab {
                            FilterPreviewTab::Matched => {
                                for m in &matched {
                                    options.push(
                                        FilterFacetOption::new(*m, Some(10))
                                            .monospace(true)
                                            .target_operator(FilterOperator::Eq),
                                    );
                                }
                            }
                            FilterPreviewTab::Unmatched => {
                                for m in &unmatched {
                                    options.push(
                                        FilterFacetOption::new(*m, Some(5))
                                            .monospace(true)
                                            .disabled(true),
                                    );
                                }
                            }
                        }
                        return FilterFacetResponse {
                            options,
                            preview: Some(FilterPreviewSummary {
                                matched_count: Some(matched.len()),
                                unmatched_count: Some(unmatched.len()),
                            }),
                            footer: Some(vec![
                                FilterHintSegment::text("RE2 regex · use "),
                                FilterHintSegment::code("(?-i)"),
                                FilterHintSegment::text(" for exact case"),
                            ]),
                            ..Default::default()
                        };
                    }
                    FilterFacetResponse {
                        options: models
                            .into_iter()
                            .map(|m| FilterFacetOption::new(m, Some(10)))
                            .collect(),
                        ..Default::default()
                    }
                })
            });
            Host(filter)
        });
        cx.run_until_parked();

        // 1. Typing invalid `/[unclosed/` in Eq mode blocks Enter commit.
        window
            .update(cx, |host, window, cx| {
                host.0.update(cx, |s, cx| {
                    s.open_field_value("model", FilterOperator::Eq, "/[unclosed/", window, cx);
                    let resp = s.matching_facet_response();
                    assert!(resp.error.is_some());
                    s.commit_step(cx);
                    assert!(s.clauses().is_empty());
                });
            })
            .unwrap();

        // 2. Typing valid `/neon/` in Eq mode switches to Regex preview, skips disabled Unmatched
        //    rows during keyboard nav, and commits `Model ~ /neon/` on Enter.
        window
            .update(cx, |host, window, cx| {
                host.0.update(cx, |s, cx| {
                    s.open_field_value("model", FilterOperator::Eq, "/neon/", window, cx);
                    assert_eq!(
                        s.effective_value_context().map(|(_, op, q, slash, _)| (op, q.to_owned(), slash)),
                        Some((FilterOperator::Regex, "neon".into(), true))
                    );
                    let resp = s.matching_facet_response();
                    assert_eq!(resp.preview.as_ref().and_then(|p| p.matched_count), Some(2));
                    assert_eq!(resp.preview.as_ref().and_then(|p| p.unmatched_count), Some(1));
                    // Switch to Unmatched tab: row 1 is disabled, so moving down wraps back to 0!
                    s.set_preview_tab(FilterPreviewTab::Unmatched, cx);
                    s.move_highlight(1);
                    assert_eq!(s.highlighted, 0);
                    s.commit_step(cx);
                    assert_eq!(s.clauses().len(), 1);
                    assert_eq!(s.clauses()[0].operator, FilterOperator::Regex);
                    assert_eq!(s.clauses()[0].values.as_slice(), &[SharedString::from("neon")]);
                });
            })
            .unwrap();

        // 3. Editing existing Regex chip pre-fills query; switching operator to OneOf does NOT
        //    carry the regex string as a checked literal value; unique_fields replaces in place.
        window
            .update(cx, |host, window, cx| {
                host.0.update(cx, |s, cx| {
                    s.edit_clause_value(0, window, cx);
                    assert_eq!(s.query, "neon");
                    s.close_menu(cx);

                    s.edit_clause_operator(0, window, cx);
                    s.choose_operator(FilterOperator::OneOf, cx);
                    match &s.draft {
                        FilterDraft::MultiValue { pending, .. } => assert!(pending.is_empty()),
                        other => panic!("expected MultiValue draft, got {other:?}"),
                    }
                    s.close_menu(cx);

                    // Unique fields: committing a new Model clause replaces the existing one.
                    s.open_field_value("model", FilterOperator::Contains, "opus", window, cx);
                    s.commit_single_value_with_op("opus".into(), Some(FilterOperator::Contains), cx);
                    assert_eq!(s.clauses().len(), 1);
                    assert_eq!(s.clauses()[0].operator, FilterOperator::Contains);
                    assert_eq!(s.clauses()[0].values.as_slice(), &[SharedString::from("opus")]);
                });
            })
            .unwrap();
        // 4. By default (slash_regex_shortcut = false), typing `/foo/` in `=` stays literal Eq.
        let default_window = cx.open_window(size(px(520.), px(320.)), move |_, cx| {
            struct Host(Entity<FilterBarState>);
            impl crate::Render for Host {
                fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                    div().w(px(460.)).child(filter_bar("fb-default-no-slash", &self.0))
                }
            }
            let filter = cx.new(|cx| {
                FilterBarState::new(
                    vec![FilterFieldDef::new("path", "Path").operators([
                        FilterOperator::Eq,
                        FilterOperator::Regex,
                    ])],
                    |_, _, _| vec![FilterFacetOption::new("/usr/local/", Some(4))],
                    cx,
                )
            });
            Host(filter)
        });
        cx.run_until_parked();
        default_window
            .update(cx, |host, window, cx| {
                host.0.update(cx, |s, cx| {
                    s.open_field_value("path", FilterOperator::Eq, "/usr/local/", window, cx);
                    assert_eq!(
                        s.effective_value_context().map(|(_, op, q, slash, _)| (op, q.to_owned(), slash)),
                        Some((FilterOperator::Eq, "/usr/local/".into(), false))
                    );
                });
            })
            .unwrap();
        cx.run_until_parked();
    }

    #[crate::test]
    fn embedded_input_supports_caret_navigation_selection_undo_and_empty_backspace(
        cx: &mut TestAppContext,
    ) {
        cx.update(crate::components::init_components);
        struct Host {
            filter: Entity<FilterBarState>,
        }
        impl crate::Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(620.)).child(filter_bar("fb-edit", &self.filter))
            }
        }
        let (host, cx) = cx.add_window_view(|_, cx| {
            let filter = cx.new(|cx| {
                FilterBarState::new(
                    vec![FilterFieldDef::new("model", "Model").operators([
                        FilterOperator::Eq,
                        FilterOperator::Regex,
                    ])],
                    |_, _, _| Vec::new(),
                    cx,
                )
            });
            Host { filter }
        });
        let filter = host.read_with(cx, |h, _| h.filter.clone());

        // 1. Open regex value with "claude|neon", move caret left 5 chars, insert "|opus".
        filter.update_in(cx, |s, window, cx| {
            s.open_field_value("model", FilterOperator::Regex, "claude|neon", window, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("left left left left left");
        cx.simulate_keystrokes("|opus");
        cx.run_until_parked();
        assert_eq!(filter.read_with(cx, |s, _| s.query.clone()), "claude|opus|neon");
        assert_eq!(
            filter.read_with(cx, |s, cx| s.input().read(cx).value().to_string()),
            "claude|opus|neon"
        );

        // 2. Home + Backspace at offset 0 of non-empty text must NOT pop the draft chip.
        cx.simulate_keystrokes("home backspace");
        cx.run_until_parked();
        assert_eq!(filter.read_with(cx, |s, _| s.query.clone()), "claude|opus|neon");
        assert_eq!(filter.read_with(cx, |s, _| s.draft_step()), 2);

        // 3. Shift+Right selection replacement + Undo.
        cx.simulate_keystrokes("shift-right shift-right shift-right shift-right shift-right shift-right");
        cx.simulate_keystrokes("gemini");
        cx.run_until_parked();
        assert_eq!(filter.read_with(cx, |s, _| s.query.clone()), "gemini|opus|neon");
        cx.simulate_keystrokes("ctrl-z");
        cx.run_until_parked();
        assert_eq!(filter.read_with(cx, |s, _| s.query.clone()), "claude|opus|neon");

        // 4. Select all + Backspace clears text while staying at value step; next Backspace on
        //    empty input steps back from SingleValue -> Operator -> Field.
        cx.simulate_keystrokes("ctrl-a backspace");
        cx.run_until_parked();
        assert_eq!(filter.read_with(cx, |s, _| s.query.clone()), "");
        assert_eq!(filter.read_with(cx, |s, _| s.draft_step()), 2);

        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
        assert_eq!(filter.read_with(cx, |s, _| s.draft_step()), 1);

        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
        assert_eq!(filter.read_with(cx, |s, _| s.draft_step()), 0);
    }
}
