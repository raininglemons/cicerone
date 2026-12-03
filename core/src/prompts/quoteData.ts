// Adapted from houshuang/ai-pr-review (MIT); see THIRD_PARTY_NOTICES.md.
export enum Tag {
  CHANGE = 'change',
  PR_TITLE = 'pr-title',
  PR_BODY = 'pr-body',
  COMMITS = 'commits',
  REVIEW_COMMENTS = 'review-comments',
  TICKET = 'ticket',
  TICKET_TITLE = 'ticket-title',
  TICKET_BODY = 'ticket-body',
  TICKET_FIELD = 'ticket-field',
  TICKET_COMMENT = 'ticket-comment',
  TICKET_OMITTED = 'ticket-omitted',
  CRITERIA = 'criteria',
  CRITERION = 'criterion',
  FILES = 'files',
  DIFF = 'diff',
  PROBLEMS = 'problems',
  INSTRUCTIONS = 'instructions',
  REQUEST = 'request',
  SECTION = 'section',
  SELECTED_LINES = 'selected-lines',
  QUESTION = 'question',
  GUIDE = 'guide',
  STALE_SECTIONS = 'stale-sections',
  UNPLACED = 'unplaced',
  REVIEWER_INSTRUCTIONS = 'reviewer-instructions',
  SECTIONS = 'sections',
  READING_ORDER = 'reading-order'
}

type Attrs = Record<string, string | number>;

const CLOSER = new RegExp(`</(?=\\s*(?:${Object.values(Tag).join('|')})(?![\\w-]))`, 'gi');

const escapeAttr = (value: string | number) =>
  String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('"', '&quot;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');

function openTag(tag: Tag, attrs: Attrs): string {
  const rendered = Object.entries(attrs).map(([name, value]) => ` ${name}="${escapeAttr(value)}"`);
  return `<${tag}${rendered.join('')}`;
}

function element(tag: Tag, inner: string, attrs: Attrs): string {
  if (inner === '') {
    return `${openTag(tag, attrs)}/>`;
  }
  return `${openTag(tag, attrs)}>\n${inner}\n</${tag}>`;
}

export function quoteData(tag: Tag, text: string, attrs: Attrs = {}): string {
  return element(tag, text.replace(CLOSER, '<\\/'), attrs);
}

// Parts must come from quoteData or quoteGroup: they are joined without escaping.
export function quoteGroup(tag: Tag, parts: string[], attrs: Attrs = {}): string {
  return element(tag, parts.join('\n'), attrs);
}
