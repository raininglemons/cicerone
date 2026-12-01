import { describe, expect, it } from 'vitest';
import { ErrorCode } from '../schema/Event.js';
import { parseJsonReply } from './parseJsonReply.js';

describe('parseJsonReply', () => {
  it('parses a bare JSON reply', () => {
    expect(parseJsonReply(' {"a":[1]}\n')).toEqual({ a: [1] });
  });

  it('strips a code fence, with or without a language', () => {
    expect(parseJsonReply('```json\n{"a":1}\n```')).toEqual({ a: 1 });
    expect(parseJsonReply('```\n[1,2]\n```\n')).toEqual([1, 2]);
  });

  it('fails with AGENT when the reply is not JSON', () => {
    expect(() => parseJsonReply('Here is the guide: {')).toThrow(
      expect.objectContaining({ code: ErrorCode.AGENT })
    );
  });
});
