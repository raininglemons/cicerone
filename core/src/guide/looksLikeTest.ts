const TEST_DIRS = new Set(['__tests__', 'test', 'tests']);

// Must agree with looks_like_test in app/src/state.rs.
export function looksLikeTest(path: string): boolean {
  const parts = path.split('/');
  const name = parts.pop() ?? '';
  return (
    name.includes('.test.') || name.includes('.spec.') || parts.some((dir) => TEST_DIRS.has(dir))
  );
}
