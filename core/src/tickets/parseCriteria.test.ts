import { describe, expect, it } from 'vitest';
import { parseCriteria } from './parseCriteria.js';

function texts(markdown: string): string[] {
  return parseCriteria(markdown).map((criterion) => criterion.text);
}

describe('parseCriteria', () => {
  it('numbers the items under an ATX heading ac-1, ac-2, … with markers removed', () => {
    const body = [
      '## Context',
      'Connections leak when every caller opens its own.',
      '',
      '## Acceptance Criteria',
      '- One ConnectionManager per process',
      '- Call sites no longer close the connection',
      '',
      '## Notes',
      '- not a criterion'
    ].join('\n');
    expect(parseCriteria(body)).toEqual([
      { id: 'ac-1', text: 'One ConnectionManager per process' },
      { id: 'ac-2', text: 'Call sites no longer close the connection' }
    ]);
  });

  it.each([
    ['### acceptance criteria:', '- a'],
    ['# Definition of Done', '* a'],
    ['## **Acceptance criteria** ##', '+ a'],
    ['**Acceptance Criteria**', '1. a'],
    ['**Definition of done:**', '1) a'],
    ['__Acceptance criteria__:', '- a'],
    ['Acceptance criteria:', '- a'],
    ['Definition  of  `done`:', '- a'],
    ['Acceptance criteria\n-------------------', '- a']
  ])('recognises the heading %j', (heading, item) => {
    expect(texts(`${heading}\n${item}`)).toEqual(['a']);
  });

  it('strips unchecked and checked task markers', () => {
    const body =
      '## Acceptance criteria\n- [ ] Retries back off\n- [x] Logs the attempt\n* [X] Done';
    expect(texts(body)).toEqual(['Retries back off', 'Logs the attempt', 'Done']);
  });

  it('joins nested items and continuation lines to the item above', () => {
    const body = [
      '## Acceptance criteria',
      '1. Reconnects after a drop',
      '   - within 5 seconds',
      '   - without losing queued writes',
      '2. Exposes a status',
      '   that the UI can poll',
      '',
      '   even across a restart',
      '3. Lazy continuation',
      'carries on here'
    ].join('\n');
    expect(texts(body)).toEqual([
      'Reconnects after a drop within 5 seconds without losing queued writes',
      'Exposes a status that the UI can poll even across a restart',
      'Lazy continuation carries on here'
    ]);
  });

  it('keeps a loose list together across blank lines', () => {
    const body = '## Acceptance criteria\n\n- first\n\n- second\n\n- third\n';
    expect(texts(body)).toEqual(['first', 'second', 'third']);
  });

  it('ends the list at a paragraph after a blank line', () => {
    const body =
      '## Acceptance criteria\n- first\n- second\n\nOut of scope: anything else.\n- stray';
    expect(texts(body)).toEqual(['first', 'second']);
  });

  it('ends the list at a heading line without a blank line', () => {
    const body = '**Definition of done**\n- first\nNotes:\n- not a criterion';
    expect(texts(body)).toEqual(['first']);
  });

  it('skips an introductory sentence between the heading and the list', () => {
    const body = '## Acceptance criteria\nThis is done when:\n\n- first\n- second';
    expect(texts(body)).toEqual(['first', 'second']);
  });

  it('takes only the first matching heading', () => {
    const body = '## Acceptance criteria\n- first\n\n## Definition of done\n- later';
    expect(texts(body)).toEqual(['first']);
  });

  it('drops empty items without leaving a gap in the ids', () => {
    const body = '## Acceptance criteria\n- [ ]\n- real\n- [x]   \n- also real';
    expect(parseCriteria(body)).toEqual([
      { id: 'ac-1', text: 'real' },
      { id: 'ac-2', text: 'also real' }
    ]);
  });

  it('handles CRLF line endings', () => {
    expect(texts('## Acceptance criteria\r\n- first\r\n- second\r\n')).toEqual(['first', 'second']);
  });

  it('returns nothing when there is no criteria heading', () => {
    const body = '## Summary\n- one\n- two\n\nAcceptance criteria are in the linked doc.';
    expect(parseCriteria(body)).toEqual([]);
  });

  it('returns nothing when the heading has no list before the next heading', () => {
    const body = '## Acceptance criteria\nTBD with design.\n\n## Tasks\n- write code';
    expect(parseCriteria(body)).toEqual([]);
  });

  it('does not take a list item that merely mentions the heading', () => {
    expect(parseCriteria('- Acceptance criteria:\n- one')).toEqual([]);
  });
});
