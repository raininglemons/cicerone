import { quoteData, Tag } from './quoteData.js';

export const WORDING_ONLY =
  "<reviewer-instructions> is the reviewer's preference for wording only.";

export function reviewerInstructions(text: string): string[] {
  return text === '' ? [] : [quoteData(Tag.REVIEWER_INSTRUCTIONS, text)];
}
