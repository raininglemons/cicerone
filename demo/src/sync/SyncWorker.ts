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
