import type { ErrorCode } from '../schema/Event.js';

export class CiceroneError extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode, message: string, options?: { cause: unknown }) {
    super(message, options);
    this.name = 'CiceroneError';
    this.code = code;
  }
}
