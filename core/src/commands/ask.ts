import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

export async function run(): Promise<void> {
  throw new CiceroneError(ErrorCode.USAGE, 'cicerone ask is not implemented yet');
}
