import { z } from 'zod';
import { CiceroneError } from '../errors/CiceroneError.js';
import type { Collected } from '../runners/spawnCollect.js';
import { spawnCollect } from '../runners/spawnCollect.js';
import type { ToolReport } from '../schema/DoctorReport.js';
import { ToolName } from '../schema/DoctorReport.js';
import { ErrorCode } from '../schema/Event.js';

const TIMEOUT_MS = 10_000;

type SignIn = { signedIn: boolean | null; account: string | null };

type SignInCheck = {
  args: string[];
  status: string;
  login: string;
  read: (ran: Collected) => SignIn;
};

type Tool = { install: string; signIn: SignInCheck | null };

const ClaudeStatus = z.object({ loggedIn: z.boolean(), email: z.string().nullish() });

export type CliTool = Exclude<ToolName, ToolName.NODE | ToolName.AZ | ToolName.AZ_DEVOPS>;

const TOOLS: Record<CliTool, Tool> = {
  [ToolName.GIT]: { install: 'xcode-select --install', signIn: null },
  [ToolName.GH]: {
    install: 'brew install gh',
    signIn: {
      args: ['api', 'user', '--jq', '.login'],
      status: 'gh auth status',
      login: 'gh auth login',
      read: ({ exitCode, stdout, stderr }) => {
        if (exitCode === 0) {
          return { signedIn: true, account: stdout.trim() || null };
        }
        return { signedIn: stderr.includes('gh auth login') ? false : null, account: null };
      }
    }
  },
  [ToolName.CLAUDE]: {
    install: 'npm install -g @anthropic-ai/claude-code',
    signIn: {
      args: ['auth', 'status'],
      status: 'claude auth status',
      login: 'claude auth login',
      read: ({ stdout }) => {
        const status = ClaudeStatus.safeParse(parseJson(stdout));
        if (!status.success) {
          return { signedIn: null, account: null };
        }
        return { signedIn: status.data.loggedIn, account: status.data.email ?? null };
      }
    }
  },
  [ToolName.CODEX]: {
    install: 'npm install -g @openai/codex',
    signIn: {
      args: ['login', 'status'],
      status: 'codex login status',
      login: 'codex login',
      // The text names the sign-in method and, for an API key, part of the key: never kept.
      read: ({ exitCode, stdout, stderr }) => {
        const text = `${stdout}\n${stderr}`;
        if (/not logged in/i.test(text)) {
          return { signedIn: false, account: null };
        }
        return { signedIn: exitCode === 0 && /logged in/i.test(text) ? true : null, account: null };
      }
    }
  },
  [ToolName.ACLI]: {
    install: 'brew tap atlassian/homebrew-acli && brew install acli',
    signIn: {
      args: ['jira', 'auth', 'status'],
      status: 'acli jira auth status',
      login: 'acli jira auth login',
      read: ({ exitCode }) => ({ signedIn: exitCode === 0, account: null })
    }
  }
};

export async function checkTool(name: CliTool | ToolName.NODE): Promise<ToolReport> {
  if (name === ToolName.NODE) {
    return report(name, { installed: true, version: versionIn(process.version) });
  }
  const tool = TOOLS[name];
  const version = await probe(name, ['--version']);
  if (version === Outcome.MISSING) {
    return report(name, { installed: false, hint: tool.install });
  }
  const isVersioned = version !== Outcome.TIMED_OUT && version.exitCode === 0;
  const installed = { installed: true, version: isVersioned ? versionIn(version.stdout) : null };
  if (tool.signIn === null) {
    return report(name, installed);
  }

  const ran = await probe(name, tool.signIn.args);
  if (ran === Outcome.MISSING || ran === Outcome.TIMED_OUT) {
    return report(name, { ...installed, signedIn: false, hint: tool.signIn.status });
  }
  const signIn = tool.signIn.read(ran);
  const hint =
    signIn.signedIn === true
      ? null
      : signIn.signedIn === false
        ? tool.signIn.login
        : tool.signIn.status;
  return report(name, { ...installed, ...signIn, hint });
}

enum Outcome {
  MISSING = 'missing',
  TIMED_OUT = 'timed-out'
}

async function probe(cmd: string, args: string[]): Promise<Collected | Outcome> {
  try {
    return await spawnCollect(cmd, args, { timeoutMs: TIMEOUT_MS });
  } catch (error) {
    if (!(error instanceof CiceroneError)) {
      throw error;
    }
    return error.code === ErrorCode.PREREQUISITE ? Outcome.MISSING : Outcome.TIMED_OUT;
  }
}

export function report(name: ToolName, found: Partial<Omit<ToolReport, 'name'>>): ToolReport {
  return {
    name,
    installed: false,
    version: null,
    signedIn: null,
    account: null,
    hint: null,
    ...found
  };
}

function versionIn(text: string): string | null {
  const line = text.split('\n')[0]?.trim() ?? '';
  return /\d+\.\d+[\w.+-]*/.exec(line)?.[0] ?? (line || null);
}

function parseJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}
