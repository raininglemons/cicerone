import type { GuideValidation } from '../schema/Guide.js';
import { SectionRole } from '../schema/Section.js';
import type { Section } from '../schema/Section.js';

type Dropped = GuideValidation['droppedTests'];

export function settleTests(sections: Section[]): {
  sections: Section[];
  droppedTests: Dropped;
} {
  const ids = new Set(sections.map(({ id }) => id));
  const droppedTests: Dropped = [];
  const settled = sections.map((section) => {
    const keeps = (id: string) =>
      section.role === SectionRole.TEST &&
      id !== section.id &&
      ids.has(id) &&
      section.uses.includes(id);
    const ranges = section.ranges.map((range) => ({
      ...range,
      tests: range.tests.filter((id) => {
        if (keeps(id)) {
          return true;
        }
        droppedTests.push({ section: section.id, tests: id });
        return false;
      })
    }));
    return { ...section, ranges };
  });
  return { sections: settled, droppedTests };
}
