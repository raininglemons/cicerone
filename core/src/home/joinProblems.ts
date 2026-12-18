import type { ListStatus } from '../schema/HomeData.js';

type Problem = NonNullable<ListStatus['problem']>;

// One banner per list: the first problem's code, and every distinct message.
export function joinProblems(problems: Problem[]): Problem | null {
  const [first] = problems;
  if (first === undefined) {
    return null;
  }
  return {
    code: first.code,
    message: [...new Set(problems.map(({ message }) => message))].join('; ')
  };
}
