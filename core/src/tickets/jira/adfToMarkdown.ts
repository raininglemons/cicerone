import { z } from 'zod';

const loose = <T extends z.ZodType>(schema: T) => schema.optional().catch(undefined);

const Node = z.object({
  type: z.string(),
  text: loose(z.string()),
  content: loose(z.array(z.unknown())),
  marks: loose(z.array(z.unknown())),
  attrs: z
    .object({
      level: loose(z.number().int().min(1).max(6)),
      order: loose(z.number().int().min(0)),
      state: loose(z.string()),
      language: loose(z.string()),
      colspan: loose(z.number().int().min(1)),
      url: loose(z.string()),
      text: loose(z.string()),
      shortName: loose(z.string()),
      timestamp: loose(z.union([z.string(), z.number()])),
      alt: loose(z.string()),
      title: loose(z.string())
    })
    .catch({})
});
type Node = z.infer<typeof Node>;

const Mark = z.object({
  type: z.string(),
  attrs: z.object({ href: loose(z.string()) }).catch({})
});

const INLINE = new Set([
  'text',
  'hardBreak',
  'mention',
  'emoji',
  'inlineCard',
  'status',
  'date',
  'media',
  'mediaInline'
]);
const ITEM = new Set(['listItem', 'taskItem']);

export function adfToMarkdown(doc: unknown): string {
  return blocks(nodes([doc]), false).join('\n\n');
}

function nodes(values: unknown[] | undefined): Node[] {
  return (values ?? []).flatMap((value) => {
    const parsed = Node.safeParse(value);
    return parsed.success ? [parsed.data] : [];
  });
}

function blocks(list: Node[], inCell: boolean): string[] {
  const out: string[] = [];
  let run: Node[] = [];
  const flush = (): void => {
    out.push(inline(run));
    run = [];
  };
  for (const node of list) {
    if (INLINE.has(node.type) || (node.content === undefined && !isBlock(node))) {
      run.push(node);
      continue;
    }
    flush();
    out.push(...block(node, inCell));
  }
  flush();
  return out.filter((text) => text.trim() !== '');
}

function isBlock(node: Node): boolean {
  return ['rule', 'blockCard', 'embedCard'].includes(node.type);
}

function block(node: Node, inCell: boolean): string[] {
  const children = nodes(node.content);
  switch (node.type) {
    case 'paragraph':
      return [inline(children)];
    case 'heading': {
      const text = inline(children);
      return [text && `${'#'.repeat(node.attrs.level ?? 1)} ${text}`];
    }
    case 'bulletList':
    case 'orderedList':
    case 'taskList':
      return [list(node, inCell)];
    case 'codeBlock':
      return [code(node, inCell)];
    case 'blockquote':
      return [
        blocks(children, inCell)
          .join('\n\n')
          .split('\n')
          .map((line) => (line ? `> ${line}` : '>'))
          .join('\n')
      ];
    case 'rule':
      return ['---'];
    case 'table':
      return [table(children)];
    case 'blockCard':
    case 'embedCard':
    case 'mediaSingle':
    case 'mediaGroup':
      return [inlineNode(node)];
    case 'expand':
    case 'nestedExpand': {
      const title = node.attrs.title?.trim() ? [node.attrs.title] : [];
      return [...title, ...blocks(children, inCell)];
    }
    default:
      return blocks(children, inCell);
  }
}

function list(node: Node, inCell: boolean): string {
  const start = node.attrs.order ?? 1;
  const out: string[] = [];
  let index = 0;
  let pad = '';
  for (const child of nodes(node.content)) {
    const [head = '', ...tail] = blocks(
      ITEM.has(child.type) ? nodes(child.content) : [child],
      inCell
    )
      .join('\n')
      .split('\n');
    if (!ITEM.has(child.type)) {
      out.push(...[head, ...tail].map((line) => line && pad + line));
      continue;
    }
    const marker =
      node.type === 'orderedList'
        ? `${start + index}. `
        : child.type === 'taskItem'
          ? `- [${child.attrs.state === 'DONE' ? 'x' : ' '}] `
          : '- ';
    index += 1;
    pad = ' '.repeat(marker.length);
    out.push(marker + head, ...tail.map((line) => line && pad + line));
  }
  return out.join('\n');
}

function code(node: Node, inCell: boolean): string {
  const text = nodes(node.content)
    .map((child) => child.text ?? '')
    .join('');
  if (inCell) {
    return text
      .split('\n')
      .filter((line) => line.trim() !== '')
      .map(codeSpan)
      .join('\n');
  }
  const fence = '`'.repeat(Math.max(3, longestTickRun(text) + 1));
  return `${fence}${node.attrs.language ?? ''}\n${text}\n${fence}`;
}

function table(rows: Node[]): string {
  const grid = rows
    .filter((row) => row.type === 'tableRow')
    .map((row) =>
      nodes(row.content).filter((cell) => cell.type === 'tableHeader' || cell.type === 'tableCell')
    );
  const cells = grid.map((row) =>
    row.flatMap((cell) => [
      cellText(cell),
      ...Array<string>((cell.attrs.colspan ?? 1) - 1).fill('')
    ])
  );
  const width = Math.max(0, ...cells.map((row) => row.length));
  if (width === 0) {
    return '';
  }
  if (!grid[0]?.some((cell) => cell.type === 'tableHeader')) {
    cells.unshift([]);
  }
  const line = (row: string[]): string =>
    `| ${[...row, ...Array<string>(width - row.length).fill('')].join(' | ')} |`;
  const [header = [], ...body] = cells;
  return [line(header), line(Array<string>(width).fill('---')), ...body.map(line)].join('\n');
}

function cellText(cell: Node): string {
  return blocks(nodes(cell.content), true)
    .join('\n')
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '')
    .join('<br>')
    .replaceAll('|', '\\|');
}

function inline(list: Node[]): string {
  const runs: { href: string | undefined; text: string }[] = [];
  for (const node of list) {
    const href = linkOf(node);
    const last = runs.at(-1);
    if (href !== undefined && last?.href === href) {
      last.text += inlineNode(node);
      continue;
    }
    runs.push({ href, text: inlineNode(node) });
  }
  return runs
    .map(({ href, text }) => (href === undefined ? text : wrap(text, '[', `](${href})`)))
    .join('');
}

function inlineNode(node: Node): string {
  const { attrs } = node;
  switch (node.type) {
    case 'text': {
      const text = node.text ?? '';
      return marks(node).some((mark) => mark.type === 'code') ? wrap(text, '', '', codeSpan) : text;
    }
    case 'hardBreak':
      return '\n';
    case 'mention':
      return attrs.text ?? '';
    case 'emoji':
      return attrs.text ?? attrs.shortName ?? '';
    case 'inlineCard':
    case 'blockCard':
    case 'embedCard':
      return attrs.url ? `<${attrs.url}>` : '';
    case 'status':
      return attrs.text ? `[${attrs.text}]` : '';
    case 'date':
      return day(attrs.timestamp);
    case 'media':
    case 'mediaInline':
      return marker('attachment', attrs.alt);
    case 'mediaSingle':
    case 'mediaGroup':
      return nodes(node.content)
        .map((child) =>
          node.type === 'mediaSingle' && child.type === 'media'
            ? marker('image', child.attrs.alt)
            : inlineNode(child)
        )
        .filter((text) => text !== '')
        .join(' ');
    default:
      return node.content === undefined ? (node.text ?? '') : inline(nodes(node.content));
  }
}

function marks(node: Node): z.infer<typeof Mark>[] {
  return (node.marks ?? []).flatMap((value) => {
    const parsed = Mark.safeParse(value);
    return parsed.success ? [parsed.data] : [];
  });
}

function linkOf(node: Node): string | undefined {
  if (node.type !== 'text') {
    return undefined;
  }
  return marks(node).find((mark) => mark.type === 'link')?.attrs.href;
}

// Spaces stay outside the markers, so a quote that ends on a word still matches across them.
function wrap(text: string, open: string, close: string, inner = (core: string) => core): string {
  const [, lead = '', core = '', trail = ''] = /^(\s*)(.*?)(\s*)$/s.exec(text) ?? [];
  return core === '' ? text : `${lead}${open}${inner(core)}${close}${trail}`;
}

function codeSpan(text: string): string {
  const ticks = '`'.repeat(longestTickRun(text) + 1);
  const pad = text.startsWith('`') || text.endsWith('`') ? ' ' : '';
  return `${ticks}${pad}${text}${pad}${ticks}`;
}

function longestTickRun(text: string): number {
  return Math.max(0, ...(text.match(/`+/g) ?? []).map((run) => run.length));
}

function marker(kind: string, alt: string | undefined): string {
  return alt ? `[${kind}: ${alt}]` : `[${kind}]`;
}

function day(timestamp: string | number | undefined): string {
  const date = new Date(Number(timestamp ?? Number.NaN));
  return Number.isNaN(date.getTime()) ? '' : date.toISOString().slice(0, 10);
}
