import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

export const watchLifeline: (onClosed: () => void) => void = () => {
  throw new CiceroneError(ErrorCode.INTERNAL, 'generate --lifeline is not implemented yet');
};
