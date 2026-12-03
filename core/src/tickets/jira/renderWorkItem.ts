import { UNSPACED } from '../../guide/unspacedScript.js';
import type { TicketComment, TicketField } from '../../schema/Ticket.js';
import { adfToMarkdown } from './adfToMarkdown.js';

const OWN_FIELDS = ['parent', 'labels', 'environment'] as const;
const CUSTOM = /^customfield_(\d+)$/;
const WORDS = /\p{L}{2,}\s+\p{L}{2,}/u;
const UNSPACED_RUN = new RegExp(`(?:${UNSPACED.source}){4}`, 'u');
const DAY = /^\d{4}-\d{2}-\d{2}$/;

type Rendered = { title: string; body: string; fields: TicketField[]; comments: TicketComment[] };
type Fields = Record<string, unknown>;

export function renderWorkItem(fields: Fields): Rendered {
  const custom = Object.keys(fields)
    .flatMap((id) => {
      const match = CUSTOM.exec(id);
      return match ? [{ id, number: Number(match[1]) }] : [];
    })
    .sort((a, b) => a.number - b.number)
    .map(({ id }) => ({ id, text: byShape(fields[id]) }));
  const own = OWN_FIELDS.map((id) => ({ id, text: ownField(id, fields[id]) }));
  return {
    title: typeof fields.summary === 'string' ? fields.summary : '',
    body: richText(fields.description),
    fields: [...own, ...custom].filter((field) => field.text !== ''),
    comments: comments(fields.comment)
  };
}

function ownField(id: (typeof OWN_FIELDS)[number], value: unknown): string {
  if (id === 'environment') {
    return byShape(value);
  }
  if (id === 'labels') {
    return Array.isArray(value)
      ? value.filter((label): label is string => typeof label === 'string').join(', ')
      : '';
  }
  const key = property(value, 'key');
  if (typeof key !== 'string') {
    return '';
  }
  const summary = property(property(value, 'fields'), 'summary');
  return typeof summary === 'string' ? `${key}: ${summary}` : key;
}

function comments(value: unknown): TicketComment[] {
  const list = property(value, 'comments');
  if (!Array.isArray(list)) {
    return [];
  }
  return list.flatMap((comment: unknown) => {
    const text = richText(property(comment, 'body'));
    if (text === '') {
      return [];
    }
    const author = property(property(comment, 'author'), 'displayName');
    const created = property(comment, 'created');
    const day = typeof created === 'string' ? created.slice(0, 10) : '';
    return [
      {
        author: typeof author === 'string' && author !== '' ? author : 'Unknown',
        date: DAY.test(day) ? day : null,
        text
      }
    ];
  });
}

function richText(value: unknown): string {
  if (typeof value === 'string') {
    return value;
  }
  return isAdf(value) ? adfToMarkdown(value) : '';
}

function byShape(value: unknown): string {
  if (isAdf(value)) {
    return adfToMarkdown(value);
  }
  if (typeof value === 'string') {
    return WORDS.test(value) || UNSPACED_RUN.test(value) ? value : '';
  }
  if (Array.isArray(value)) {
    const values = value.map(selected);
    return values.every((text) => text !== null) ? values.join(', ') : '';
  }
  return selected(value) ?? '';
}

// Only `value` and `child.value` are read: a select option also carries ids and self URLs.
function selected(value: unknown): string | null {
  const chosen = property(value, 'value');
  if (typeof chosen !== 'string') {
    return null;
  }
  const child = property(property(value, 'child'), 'value');
  return typeof child === 'string' ? `${chosen} / ${child}` : chosen;
}

function isAdf(value: unknown): boolean {
  return property(value, 'type') === 'doc' && Array.isArray(property(value, 'content'));
}

function property(value: unknown, name: string): unknown {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return undefined;
  }
  return (value as Record<string, unknown>)[name];
}
