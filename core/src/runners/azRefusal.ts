export function azRefusal(stderr: string): string {
  const lines = stderr
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '' && !line.startsWith('WARNING:'))
    .map((line) => line.replace(/^ERROR:\s*/, ''));
  return lines.length === 0 ? 'az failed and gave no reason' : lines.join('; ');
}
