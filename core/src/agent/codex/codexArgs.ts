export function codexArgs({
  sessionId,
  worktree,
  model,
  effort,
  schemaPath
}: {
  sessionId: string | null;
  worktree: string;
  model: string;
  effort: string | null;
  schemaPath: string | null;
}): string[] {
  // `exec resume` rejects --sandbox and --color (codex exec resume --help, M1); -c sets the same key.
  const head =
    sessionId === null
      ? ['exec', '--json', '--color', 'never', '--sandbox', 'read-only']
      : ['exec', 'resume', sessionId, '--json', '-c', 'sandbox_mode="read-only"'];
  return [
    ...head,
    '-c',
    'approval_policy="never"',
    '--ignore-user-config',
    '-c',
    'project_doc_max_bytes=0',
    '-c',
    `projects.${JSON.stringify(worktree)}.trust_level="untrusted"`,
    '--model',
    model,
    ...(effort === null ? [] : ['-c', `model_reasoning_effort=${JSON.stringify(effort)}`]),
    ...(schemaPath === null ? [] : ['--output-schema', schemaPath]),
    '-'
  ];
}
