import type { Criterion } from '../schema/Ticket.js';

const CRITERIA_HEADINGS = ['acceptance criteria', 'definition of done'];

const ATX_HEADING = /^#{1,6}\s+(.*)$/;
const BOLD_LINE = /^(\*\*|__)(.+)\1:?$/;
const LIST_MARKER = /^(?:[-*+]|\d+[.)])\s+(?:\[[ xX]\]\s*)?/;

type Line = { indent: number; text: string };

export function parseCriteria(markdown: string): Criterion[] {
  const lines = markdown.split('\n').map(toLine);
  const headingAt = lines.findIndex((line) => isCriteriaHeading(line.text));
  if (headingAt === -1) {
    return [];
  }
  const items = collectItems(lines.slice(headingAt + 1));
  return items
    .map((text) => text.replace(/\s+/g, ' ').trim())
    .filter((text) => text !== '')
    .map((text, index) => ({ id: `ac-${index + 1}`, text }));
}

function collectItems(lines: Line[]): string[] {
  const items: string[] = [];
  let topIndent = -1;
  let isAfterBlank = false;
  for (const { indent, text } of lines) {
    if (text === '') {
      isAfterBlank = true;
      continue;
    }
    const item = itemText(text);
    if (topIndent === -1) {
      if (item !== null) {
        topIndent = indent;
        items.push(item);
        isAfterBlank = false;
        continue;
      }
      // Prose between the heading and its list ("Done when:") is skipped; a real heading means no list.
      if (isStrongHeading(text)) {
        return [];
      }
      continue;
    }
    if (indent > topIndent) {
      items[items.length - 1] += ` ${item ?? text}`;
      isAfterBlank = false;
      continue;
    }
    if (item !== null) {
      items.push(item);
      isAfterBlank = false;
      continue;
    }
    if (isAfterBlank || isHeading(text)) {
      return items;
    }
    items[items.length - 1] += ` ${text}`;
  }
  return items;
}

function itemText(text: string): string | null {
  const marker = LIST_MARKER.exec(text);
  return marker ? text.slice(marker[0].length) : null;
}

function toLine(raw: string): Line {
  const expanded = raw.replace(/\t/g, '    ');
  const text = expanded.trim();
  return { indent: expanded.length - expanded.trimStart().length, text };
}

function isStrongHeading(text: string): boolean {
  return ATX_HEADING.test(text) || BOLD_LINE.test(text);
}

function isHeading(text: string): boolean {
  return isStrongHeading(text) || text.endsWith(':');
}

function isCriteriaHeading(text: string): boolean {
  const bare = text
    .replace(/^#{1,6}\s+/, '')
    .replace(/\s#+$/, '')
    .replace(/[*_`]/g, '')
    .trim()
    .replace(/:$/, '')
    .replace(/\s+/g, ' ')
    .trim()
    .toLowerCase();
  return CRITERIA_HEADINGS.includes(bare);
}
