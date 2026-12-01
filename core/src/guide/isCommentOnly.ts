import { extname } from 'node:path';
import type { DiffLine } from '../schema/DiffLine.js';

const syntaxes: [prefixes: string[], extensions: string[]][] = [
  [
    ['//', '/*', '*'],
    [
      ...['c', 'h', 'cc', 'cpp', 'cxx', 'hpp', 'cs'],
      ...['js', 'jsx', 'mjs', 'cjs', 'ts', 'tsx', 'mts', 'cts'],
      ...['rs', 'go', 'java', 'swift', 'kt', 'kts']
    ]
  ],
  [['#'], ['py', 'sh', 'bash', 'zsh', 'rb', 'yml', 'yaml', 'toml']],
  [['--'], ['sql', 'lua']],
  [
    ['<!--', '-->'],
    ['html', 'htm', 'xml', 'vue', 'md', 'markdown']
  ]
];

const prefixesOf = new Map(
  syntaxes.flatMap(([prefixes, extensions]) => extensions.map((ext) => [ext, prefixes] as const))
);

export function isCommentOnly(path: string, lines: DiffLine[]): boolean {
  const prefixes = prefixesOf.get(extname(path).slice(1).toLowerCase());
  if (prefixes === undefined || lines.length === 0) {
    return false;
  }
  return lines.every(({ text }) => {
    const trimmed = text.trim();
    return trimmed === '' || prefixes.some((prefix) => trimmed.startsWith(prefix));
  });
}
