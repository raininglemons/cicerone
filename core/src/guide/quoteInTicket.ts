import type { Ticket } from '../schema/Ticket.js';
import { UNSPACED } from './unspacedScript.js';

const MIN_WORDS = 3;
const MIN_CHARS = 15;
const MIN_UNSPACED_CHARS = 6;

const BREAK = /<br\s*\/?>/g;
const AUTOLINK = /<(https?:\/\/[^\s<>]+)>/g;
const LIST_MARKER = /^([^\S\n]*)(?:[-*+]|\d+[.)])[^\S\n]+(?:\[[ x]\][^\S\n]+)?/gm;
const LINK = /!?\[([^\]\n]*)\]\([^)\n]*\)/g;
const BACKTICK = /`/g;
const BAR = /\|/g;
const LETTER = /\p{L}/gu;
const SEPARATORS = /(?:(?!(?<=\p{Nd})[.,]\p{Nd})[\p{Z}\p{C}\p{P}])+/gu;

function normalize(text: string): string {
  return text
    .normalize('NFKC')
    .toLowerCase()
    .replace(BREAK, '\n')
    .replace(AUTOLINK, '$1')
    .replace(LIST_MARKER, '$1')
    .replace(LINK, '$1')
    .replace(BACKTICK, '')
    .replace(BAR, ' ')
    .replace(SEPARATORS, ' ')
    .trim();
}

function isLongEnough(normal: string): boolean {
  const letters = normal.match(LETTER) ?? [];
  const isUnspaced = letters.length > 0 && letters.every((letter) => UNSPACED.test(letter));
  const minChars = isUnspaced ? MIN_UNSPACED_CHARS : MIN_CHARS;
  return normal.split(' ').length >= MIN_WORDS || [...normal].length >= minChars;
}

function sitsIn(part: string, normal: string): boolean {
  const chars = [...normal];
  const isFreeStart = UNSPACED.test(chars[0] ?? '');
  const isFreeEnd = UNSPACED.test(chars.at(-1) ?? '');
  for (let at = part.indexOf(normal); at !== -1; at = part.indexOf(normal, at + 1)) {
    const before = part[at - 1];
    const after = part[at + normal.length];
    const isStartOk = isFreeStart || before === undefined || before === ' ';
    const isEndOk = isFreeEnd || after === undefined || after === ' ';
    if (isStartOk && isEndOk) {
      return true;
    }
  }
  return false;
}

export function quoteInTicket(quote: string | null, ticket: Ticket): boolean {
  if (quote === null) {
    return false;
  }
  const normal = normalize(quote);
  if (!isLongEnough(normal)) {
    return false;
  }
  const parts = [
    ticket.title,
    ticket.body,
    ...ticket.fields.map(({ text }) => text),
    ...ticket.comments.map(({ text }) => text)
  ];
  return parts.some((part) => sitsIn(normalize(part), normal));
}
