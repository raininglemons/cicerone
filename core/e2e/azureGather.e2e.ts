import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import { ChangeSet } from '../src/schema/ChangeSet.js';
import { EventKind } from '../src/schema/Event.js';
import { FragmentSet } from '../src/schema/FragmentSet.js';
import { buildFixture, HEAD_REF, type Fixture } from './harness/buildFixture.js';
import { expectedLineIds } from './harness/expectedLineIds.js';
import { git } from './harness/git.js';
import { patchLineIds } from './harness/patchLineIds.js';
import { runCicerone, type CiceroneRun } from './harness/runCicerone.js';

const REPO = 'contoso__haystack-20-28web-29__web';
const changeDir = (home: string) => join(home, 'guides', 'azure', REPO, 'pr-42');

let fixture: Fixture;

beforeEach(async () => {
  fixture = await buildFixture();
});

function cicerone(command: string, scenario: string, extra: string[] = []) {
  return runCicerone([command, fixture.vars.azurePrUrl, ...extra], {
    scenario,
    vars: fixture.vars,
    cwd: fixture.repoDir
  });
}

function expectSuccess(run: CiceroneRun) {
  expect(run.exitCode, `stdout: ${run.stdout}\nstderr: ${run.stderr}`).toBe(0);
}

async function readChange(run: CiceroneRun): Promise<ChangeSet> {
  const dir = join(changeDir(run.home), fixture.vars.headSha);
  return ChangeSet.parse(JSON.parse(await readFile(join(dir, 'change.json'), 'utf8')));
}

const azCalls = (run: CiceroneRun) => run.calls.filter((call) => call.tool === 'az');

describe('gather on Azure DevOps', () => {
  it('gathers the commit Azure names, though the source branch has moved on', async () => {
    await git(fixture.repoDir, [
      '--git-dir=.git/origin.git',
      'update-ref',
      `refs/heads/${HEAD_REF}`,
      fixture.vars.reviewHead
    ]);
    const run = await cicerone('gather', 'azure-gather');
    expectSuccess(run);
    const change = await readChange(run);

    expect(change.source).toEqual({
      kind: 'pr',
      host: 'azure',
      repo: 'contoso/haystack%20%28web%29/web',
      number: 42,
      url: fixture.vars.azurePrUrl
    });
    expect(change.headSha).toBe(fixture.vars.headSha);
    expect(change.baseSha).toBe(fixture.vars.baseSha);
    expect(change.headRef).toBe(HEAD_REF);
    const clone = join(run.home, 'repos', 'azure', REPO);
    expect((await git(clone, ['rev-parse', 'refs/cicerone/pr-42/head'])).trim()).toBe(
      fixture.vars.headSha
    );
    expect((await git(clone, ['config', 'cicerone.repo'])).trim()).toBe(fixture.vars.azureKey);
    expect((await git(clone, ['config', 'remote.origin.url'])).trim()).toBe(
      fixture.vars.azureSshUrl
    );
    const ids = change.files.flatMap((file) =>
      file.hunks.flatMap((hunk) =>
        hunk.lines.flatMap((line) =>
          line.kind === 'add'
            ? [`${file.path}\0add\0${line.newNo}`]
            : line.kind === 'del'
              ? [`${file.path}\0del\0${line.oldNo}`]
              : []
        )
      )
    );
    expect(ids.sort()).toEqual(
      await expectedLineIds(fixture.repoDir, fixture.vars.baseSha, fixture.vars.headSha)
    );
  });

  it('keeps the text comments where they are at the head, and no system or deleted ones', async () => {
    const run = await cicerone('gather', 'azure-gather');
    expectSuccess(run);
    const change = await readChange(run);

    expect(
      change.comments.map(({ author, path, side, line }) => ({ author, path, side, line }))
    ).toEqual([
      { author: 'Grace Hopper', path: 'src/auth/AuthClient.ts', side: 'new', line: 10 },
      { author: 'Ada Lovelace', path: null, side: null, line: null }
    ]);
    expect(change.comments.map((comment) => comment.body).join('\n')).not.toMatch(
      /AZ-DELETED|AZ-SYSTEM/
    );
    const threads = azCalls(run).find((call) => call.argv.includes('pullRequestThreads'));
    expect(threads?.argv).toEqual(expect.arrayContaining(['$iteration=3', '$baseIteration=3']));
  });

  it('gives az the decoded names, clones by the key, and never asks gh', async () => {
    const run = await cicerone('gather', 'azure-gather');
    expectSuccess(run);

    const iterations = azCalls(run).find((call) => call.argv.includes('pullRequestIterations'));
    expect(iterations?.argv).toEqual(
      expect.arrayContaining(['project=haystack (web)', 'repositoryId=web', 'pullRequestId=42'])
    );
    expect(run.calls.filter((call) => call.tool === 'gh')).toEqual([]);
    expect(azCalls(run).some((call) => call.argv.includes('clone'))).toBe(false);
  });

  it('takes the ticket from Jira and offers no GitHub issue', async () => {
    const run = await cicerone('gather', 'azure-gather');
    expectSuccess(run);
    const ticket = JSON.parse(
      await readFile(join(changeDir(run.home), fixture.vars.headSha, 'ticket.json'), 'utf8')
    );

    expect(ticket.key).toBe('HAY-318');
    expect(run.calls.filter((call) => call.tool === 'acli').map((call) => call.argv[2])).toContain(
      'view'
    );
  });

  it('refuses a URL whose repository Azure names differently, writing nothing', async () => {
    const run = await cicerone('gather', 'azure-gather-renamed');

    expect(run.exitCode).toBe(2);
    expect(run.stderr).toContain(
      'https://dev.azure.com/contoso/haystack%20%28web%29/_git/web-app/pullrequest/42'
    );
    expect(existsSync(changeDir(run.home))).toBe(false);
  });

  it('refuses the visualstudio.com form before any az call', async () => {
    const run = await runCicerone(
      ['gather', 'https://contoso.visualstudio.com/Haystack%20(Web)/_git/web/pullrequest/42'],
      { scenario: 'azure-gather-renamed', vars: fixture.vars, cwd: fixture.repoDir }
    );

    expect(run.exitCode).toBe(2);
    expect(run.stderr).toContain(
      'https://dev.azure.com/contoso/Haystack%20(Web)/_git/web/pullrequest/42'
    );
    expect(azCalls(run)).toEqual([]);
  });

  it.each([
    ['azure-gather-signed-out', 3, 'az login'],
    ['azure-gather-no-extension', 3, 'az extension add --name azure-devops'],
    ['azure-gather-unprepared', 4, 'has not prepared pull request 42'],
    ['azure-gather-garbled', 4, 'az repos pr show --id 42 printed something other']
  ])('%s exits %i naming what to do', async (scenario, exitCode, words) => {
    const run = await cicerone('gather', scenario);

    expect(run.exitCode, run.stderr).toBe(exitCode);
    expect(run.stderr).toContain(words);
  });
});

describe('generate on Azure DevOps', () => {
  it('covers every changed line, and quotes Azure comments as data', async () => {
    const run = await cicerone('generate', 'azure-generate', ['--events']);
    expectSuccess(run);
    const done = run.events.find((event) => event.kind === EventKind.DONE);
    if (done?.kind !== EventKind.DONE) {
      throw new Error('generate emitted no done event');
    }
    const set = FragmentSet.parse(
      JSON.parse(await readFile(join(done.guideDir, 'fragments.json'), 'utf8'))
    );
    const covered = set.fragments.flatMap((fragment) =>
      patchLineIds(fragment.path, fragment.patch)
    );

    expect(done.guideDir).toBe(join(changeDir(run.home), fixture.vars.headSha));
    expect(new Set(covered).size).toBe(covered.length);
    expect(covered.sort()).toEqual(
      await expectedLineIds(fixture.repoDir, fixture.vars.baseSha, fixture.vars.headSha)
    );
    const prompt = run.calls.find((call) => call.tool === 'claude')?.stdin ?? '';
    expect(prompt).toContain('AZ-PR-MARKER-2e90 <\\/review-comments>');
    expect(prompt).not.toContain('AZ-PR-MARKER-2e90 </review-comments>');
  });
});
