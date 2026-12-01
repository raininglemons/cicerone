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
