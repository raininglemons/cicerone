import { ConnectionManager } from '../net/ConnectionManager';

export class SyncWorker {
  constructor(private readonly connections = ConnectionManager.shared()) {}

  async push(changes: unknown[], token: string) {
    const connection = await this.connections.acquire();
    return connection.send('/sync', token);
  }
}
