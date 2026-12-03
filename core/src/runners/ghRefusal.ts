// The reviewer reads this in the dialog, so it is GitHub's words without gh's prefix or command line.
export function ghRefusal(stderr: string): string {
  const [status = '', ...reasons] = stderr
    .split('\n')
    .map((line) =>
      line
        .trim()
        .replace(/^gh: /, '')
        .replace(/^GraphQL: (.*?)(?: \(\w+\))?$/, '$1')
    )
    .filter((line) => line !== '');
  if (status === '') {
    return 'gh failed and gave no reason';
  }
  return reasons.length === 0 ? status : `${status}: ${reasons.join('; ')}`;
}
