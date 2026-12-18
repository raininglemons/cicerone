import type { BranchRules, HomeData } from '../schema/HomeData.js';
import { formatRepoRef } from '../schema/RepoRef.js';
import type { RepoRef } from '../schema/RepoRef.js';

export type AskedRules = Omit<BranchRules, 'fetchedAt' | 'failedAt' | 'failedBranches'>;
// A partial answer keeps what was read; a problem alongside it still starts the back-off.
export type AskRules = (
  ref: RepoRef,
  branches: string[],
  known: BranchRules | null
) => Promise<(AskedRules & { problem?: string; failed?: string[] }) | { problem: string }>;
export type IsProtected = (repo: string, branch: string) => boolean;

export type Rules = {
  ensure: (ref: RepoRef, branches: string[]) => Promise<void>;
  noteDefault: (ref: RepoRef, branch: string, now: string) => void;
  defaultOf: (ref: RepoRef) => string | null;
  isProtected: IsProtected;
  all: () => HomeData['branchRules'];
};

const EVERY_MS = 24 * 60 * 60 * 1000;
const RETRY_MS = 60 * 60 * 1000;

export function branchRules(cache: HomeData, now: string, ask: AskRules): Rules {
  const age = (at: string) => Date.parse(now) - Date.parse(at);
  const known = new Map(
    Object.entries(cache.branchRules).filter(([, rules]) => age(rules.fetchedAt) < EVERY_MS)
  );
  const queue = new Map<string, Promise<void>>();

  const missingOf = (key: string, branches: string[]): string[] | null => {
    const rules = known.get(key);
    if (!rules) {
      return branches;
    }
    if (rules.checked === null || (rules.failedAt !== null && age(rules.failedAt) < RETRY_MS)) {
      return null;
    }
    const waiting = (branch: string) => {
      const at = rules.failedBranches[branch];
      return at !== undefined && age(at) < RETRY_MS;
    };
    const missing = branches.filter(
      (branch) =>
        branch !== rules.defaultBranch && !rules.checked?.includes(branch) && !waiting(branch)
    );
    return missing.length > 0 || rules.defaultBranch === null ? missing : null;
  };

  const fetch = async (ref: RepoRef, branches: string[]): Promise<void> => {
    const key = formatRepoRef(ref);
    const missing = missingOf(key, [...new Set(branches)]);
    if (missing === null) {
      return;
    }
    const before = known.get(key) ?? null;
    const answer = await ask(ref, missing, before);
    if (answer.problem !== undefined) {
      process.stderr.write(
        `could not read the protected branches of ${ref.repo}: ${answer.problem}\n`
      );
    }
    const read = 'checked' in answer ? answer : null;
    known.set(key, {
      fetchedAt: before?.fetchedAt ?? now,
      defaultBranch: read?.defaultBranch ?? before?.defaultBranch ?? null,
      protected: [...new Set([...(before?.protected ?? []), ...(read?.protected ?? [])])],
      checked:
        read?.checked === null
          ? null
          : [...new Set([...(before?.checked ?? []), ...(read?.checked ?? [])])],
      failedAt: answer.problem !== undefined && read === null ? now : null,
      failedBranches: {
        ...Object.fromEntries(
          Object.entries(before?.failedBranches ?? {}).filter(([, at]) => age(at) < RETRY_MS)
        ),
        ...Object.fromEntries((read?.failed ?? []).map((branch) => [branch, now]))
      }
    });
  };

  return {
    ensure: (ref, branches) => {
      const key = formatRepoRef(ref);
      const next = (queue.get(key) ?? Promise.resolve()).then(() => fetch(ref, branches));
      queue.set(key, next);
      return next;
    },
    noteDefault: (ref, branch, at) => {
      const key = formatRepoRef(ref);
      const rules = known.get(key);
      known.set(
        key,
        rules
          ? { ...rules, defaultBranch: branch }
          : {
              fetchedAt: at,
              defaultBranch: branch,
              protected: [],
              checked: [],
              failedAt: null,
              failedBranches: {}
            }
      );
    },
    defaultOf: (ref) => known.get(formatRepoRef(ref))?.defaultBranch ?? null,
    isProtected: protectedIn(known),
    all: () => Object.fromEntries(known)
  };
}

export function protectedIn(
  rules: HomeData['branchRules'] | Map<string, BranchRules>
): IsProtected {
  return (repo, branch) => {
    const found = rules instanceof Map ? rules.get(repo) : rules[repo];
    return (
      found !== undefined &&
      (branch === found.defaultBranch ||
        found.protected.some((name) =>
          name.endsWith('*') ? branch.startsWith(name.slice(0, -1)) : name === branch
        ))
    );
  };
}
