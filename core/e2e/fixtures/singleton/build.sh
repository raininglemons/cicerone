#!/usr/bin/env bash
# Builds the synthetic acceptance case: per-client connections become one ConnectionManager singleton.
# Usage: build.sh <dest>. Commits use fixed identities and dates, so every SHA is stable.
set -euo pipefail

dest="$1"
rm -rf "$dest"
mkdir -p "$dest"
cd "$dest"

export GIT_AUTHOR_NAME=Fixture GIT_AUTHOR_EMAIL=fixture@example.com
export GIT_COMMITTER_NAME=Fixture GIT_COMMITTER_EMAIL=fixture@example.com
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

commit() {
  export GIT_AUTHOR_DATE="$1" GIT_COMMITTER_DATE="$1"
  git add -A
  git commit -q -m "$2"
}

git init -q -b main
mkdir -p src/net src/auth src/sync test assets docs

cat > src/net/openConnection.ts <<'EOF'
export type Connection = {
  closed: boolean;
  send(path: string, token: string): Promise<unknown>;
  on(event: 'close', listener: () => void): void;
  close(): void;
};

export async function openConnection(endpoint: string): Promise<Connection> {
  const socket = await dial(endpoint);
  return socket;
}

declare function dial(endpoint: string): Promise<Connection>;
EOF

cat > src/auth/AuthClient.ts <<'EOF'
import { openConnection, type Connection } from '../net/openConnection';

export class AuthClient {
  private connection?: Connection;
  private retries = 0;

  constructor(
    private readonly endpoint: string,
    private token: string
  ) {}

  async request(path: string) {
    if (!this.connection || this.connection.closed) {
      this.connection = await openConnection(this.endpoint);
      this.connection.on('close', () => this.reconnect());
    }
    return this.connection.send(path, this.token);
  }

  setToken(token: string) {
    this.token = token;
  }

  private async reconnect() {
    if (this.retries > 3) {
      return;
    }
    this.retries += 1;
    this.connection = await openConnection(this.endpoint);
  }

  close() {
    this.connection?.close();
  }
}
EOF

cat > src/auth/tokenRefresh.ts <<'EOF'
import type { AuthClient } from './AuthClient';

export async function refreshToken(client: AuthClient, fetchToken: () => Promise<string>) {
  const token = await fetchToken();
  client.setToken(token);
  client.close();
  await client.request('/session');
}
EOF

cat > src/sync/reconnectLoop.ts <<'EOF'
export async function reconnectLoop(open: () => Promise<void>, attempts = 5) {
  for (let attempt = 0; attempt < attempts; attempt += 1) {
    try {
      await open();
      return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 2 ** attempt * 100));
    }
  }
  throw new Error('could not reconnect');
}
EOF

cat > src/sync/SyncWorker.ts <<'EOF'
import { openConnection, type Connection } from '../net/openConnection';
import { reconnectLoop } from './reconnectLoop';

export class SyncWorker {
  private connection?: Connection;

  constructor(private readonly endpoint: string) {}

  async start() {
    await reconnectLoop(async () => {
      this.connection = await openConnection(this.endpoint);
      this.connection.on('close', () => this.start());
    });
  }

  async push(changes: unknown[], token: string) {
    if (!this.connection) {
      throw new Error('SyncWorker not started');
    }
    return this.connection.send('/sync', token);
  }

  stop() {
    this.connection?.close();
  }
}
EOF

cat > src/index.ts <<'EOF'
export { AuthClient } from './auth/AuthClient';
export { refreshToken } from './auth/tokenRefresh';
export { SyncWorker } from './sync/SyncWorker';
export { openConnection } from './net/openConnection';
EOF

cat > test/AuthClient.test.ts <<'EOF'
import { AuthClient } from '../src/auth/AuthClient';

test('opens a connection on first request', async () => {
  const client = new AuthClient('wss://example.test', 'token');
  await client.request('/me');
  client.close();
});
EOF

cat > docs/connections.md <<'EOF'
# Connections

Each client opens its own connection and reconnects on close.
EOF

printf 'connection limits: 1 per client' > NOTES.txt
printf '\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x01' > assets/logo.png

commit '2026-11-20T10:00:00Z' 'Initial client library'

git checkout -q -b feature/HAY-318-connection-singleton

git mv src/net/openConnection.ts src/net/transport.ts
cat > src/net/transport.ts <<'EOF'
export type Connection = {
  closed: boolean;
  send(path: string, token: string): Promise<unknown>;
  on(event: 'close', listener: () => void): void;
  close(): void;
};

export async function openTransport(endpoint: string): Promise<Connection> {
  return dial(endpoint);
}

declare function dial(endpoint: string): Promise<Connection>;
EOF

cat > src/net/ConnectionManager.ts <<'EOF'
import { openTransport, type Connection } from './transport';

export class ConnectionManager {
  private static instance?: ConnectionManager;
  private connection?: Connection;
  private opening?: Promise<Connection>;

  private constructor(private readonly endpoint: string) {}

  static shared(endpoint = 'wss://api.example.test'): ConnectionManager {
    ConnectionManager.instance ??= new ConnectionManager(endpoint);
    return ConnectionManager.instance;
  }

  async acquire(): Promise<Connection> {
    if (this.connection && !this.connection.closed) {
      return this.connection;
    }
    this.opening ??= this.open();
    return this.opening;
  }

  async reconnect(): Promise<Connection> {
    this.connection?.close();
    this.connection = undefined;
    return this.acquire();
  }

  dispose() {
    this.connection?.close();
    ConnectionManager.instance = undefined;
  }

  private async open(): Promise<Connection> {
    try {
      const connection = await openTransport(this.endpoint);
      connection.on('close', () => void this.reconnect());
      this.connection = connection;
      return connection;
    } finally {
      this.opening = undefined;
    }
  }
}
EOF
commit '2026-11-21T09:00:00Z' 'Add ConnectionManager singleton'

cat > src/auth/AuthClient.ts <<'EOF'
import { ConnectionManager } from '../net/ConnectionManager';

export class AuthClient {
  constructor(
    private token: string,
    private readonly connections = ConnectionManager.shared()
  ) {}

  async request(path: string) {
    const connection = await this.connections.acquire();
    return connection.send(path, this.token);
  }

  setToken(token: string) {
    this.token = token;
  }
}
EOF

cat > src/auth/tokenRefresh.ts <<'EOF'
import type { AuthClient } from './AuthClient';

export async function refreshToken(client: AuthClient, fetchToken: () => Promise<string>) {
  client.setToken(await fetchToken());
}
EOF

git rm -q src/sync/reconnectLoop.ts

cat > src/sync/SyncWorker.ts <<'EOF'
import { ConnectionManager } from '../net/ConnectionManager';

export class SyncWorker {
  constructor(private readonly connections = ConnectionManager.shared()) {}

  async push(changes: unknown[], token: string) {
    const connection = await this.connections.acquire();
    return connection.send('/sync', token);
  }
}
EOF
commit '2026-11-21T11:00:00Z' 'Move connection lifecycle out of AuthClient and SyncWorker'

cat > src/index.ts <<'EOF'
export { AuthClient } from './auth/AuthClient';
export { refreshToken } from './auth/tokenRefresh';
export { SyncWorker } from './sync/SyncWorker';
export { ConnectionManager } from './net/ConnectionManager';
export { openTransport } from './net/transport';
EOF

cat > test/AuthClient.test.ts <<'EOF'
import { AuthClient } from '../src/auth/AuthClient';
import { ConnectionManager } from '../src/net/ConnectionManager';

test('requests through the shared connection', async () => {
  const client = new AuthClient('token');
  await client.request('/me');
  ConnectionManager.shared().dispose();
});
EOF

cat > test/ConnectionManager.test.ts <<'EOF'
import { ConnectionManager } from '../src/net/ConnectionManager';

test('shared() returns one instance', () => {
  expect(ConnectionManager.shared()).toBe(ConnectionManager.shared());
});

test('concurrent acquire() opens one connection', async () => {
  const manager = ConnectionManager.shared();
  const [a, b] = await Promise.all([manager.acquire(), manager.acquire()]);
  expect(a).toBe(b);
  manager.dispose();
});
EOF

printf 'connection limits: 1 per process' > NOTES.txt
printf '\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x02' > assets/logo.png
git mv docs/connections.md docs/connection-manager.md
commit '2026-11-21T14:00:00Z' 'Update exports and tests for the shared connection'

git checkout -q main
cat > README.md <<'EOF'
# client library

Connections to the example API.
EOF
commit '2026-11-22T08:00:00Z' 'Add README'

git init -q --bare -b main .git/origin.git
git push -q .git/origin.git main feature/HAY-318-connection-singleton:refs/pull/7/head
git remote add origin https://github.com/raininglemons/cicerone.git
git config "url.$PWD/.git/origin.git.insteadOf" https://github.com/raininglemons/cicerone.git
