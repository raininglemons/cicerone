import type { ListStatus } from '../schema/HomeData.js';

type Problem = NonNullable<ListStatus['problem']>;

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
