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
