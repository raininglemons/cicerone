import { describe, expect, it } from 'vitest';
import { renderWorkItem } from './renderWorkItem.js';

const doc = (text: string) => ({
  type: 'doc',
  version: 1,
  content: [{ type: 'paragraph', content: [{ type: 'text', text }] }]
});

const user = {
  self: 'https://internal.example/rest/api/3/user?accountId=acc-1',
  accountId: 'acc-1',
  emailAddress: 'pat.person@example.com',
  avatarUrls: { '48x48': 'https://internal.example/avatar/acc-1' },
  displayName: 'Pat Person',
  active: true,
  timeZone: 'Europe/London'
};

const option = (value: string, extra: Record<string, unknown> = {}) => ({
  self: 'https://internal.example/rest/api/3/customFieldOption/1',
  id: '1',
  value,
  ...extra
});

const fieldsOf = (fields: Record<string, unknown>) => renderWorkItem(fields).fields;

describe('renderWorkItem', () => {
  it('takes the title from summary and the body from an ADF or string description', () => {
    expect(renderWorkItem({ summary: 'One socket', description: doc('Share it.') })).toMatchObject({
      title: 'One socket',
      body: 'Share it.'
    });
    expect(renderWorkItem({ description: 'Plain *wiki* text' }).body).toBe('Plain *wiki* text');
    expect(renderWorkItem({ summary: 3, description: { type: 'paragraph' } })).toMatchObject({
      title: '',
      body: ''
    });
  });

  it('keeps parent as key and summary, labels joined, and environment by shape', () => {
    expect(
      fieldsOf({
        parent: {
          id: '9',
          key: 'HAY-1',
          self: 'https://internal.example/9',
          fields: { summary: 'Epic' }
        },
        labels: ['net', 'sync'],
        environment: doc('Staging cluster only')
      })
    ).toEqual([
      { id: 'parent', text: 'HAY-1: Epic' },
      { id: 'labels', text: 'net, sync' },
      { id: 'environment', text: 'Staging cluster only' }
    ]);
  });

  it("drops Jira's other fields, status, issuetype and attachment among them", () => {
    expect(
      fieldsOf({
        status: { name: 'In Review', statusCategory: { name: 'In Progress' } },
        issuetype: { name: 'Story' },
        attachment: [
          { filename: 'trace.txt', content: 'https://internal.example/a/1', author: user }
        ],
        assignee: user,
        reporter: user,
        priority: { name: 'Medium' },
        created: '2026-11-18T09:12:00.000+0000',
        votes: { votes: 0 },
        subtasks: []
      })
    ).toEqual([]);
  });

  it('keeps custom fields by the shape of their value, in order of the id number', () => {
    expect(
      fieldsOf({
        customfield_10100: doc('Criteria live here'),
        customfield_9000: option('Mobile', { child: option('iOS') }),
        customfield_10020: [option('iOS'), option('Android')],
        customfield_10010: option('Mobile', { disabled: false }),
        customfield_10030: 'A sentence of prose',
        customfield_10031: '接続を共有する',
        customfield_10032: doc('')
      })
    ).toEqual([
      { id: 'customfield_9000', text: 'Mobile / iOS' },
      { id: 'customfield_10010', text: 'Mobile' },
      { id: 'customfield_10020', text: 'iOS, Android' },
      { id: 'customfield_10030', text: 'A sentence of prose' },
      { id: 'customfield_10031', text: '接続を共有する' },
      { id: 'customfield_10100', text: 'Criteria live here' }
    ]);
  });

  it.each([
    ['null', null],
    ['an empty string', ''],
    ['an empty array', []],
    ['an empty object', {}],
    ['a rank', '0|i0003b:'],
    ['a key', 'HAY-300'],
    ['an id', '10421'],
    ['a {} string', '{}'],
    ['a timestamp', '2026-11-18T09:12:00.000+0000'],
    ['a URL', 'https://example.atlassian.net/browse/HAY-1'],
    ['a short unspaced run', '接続'],
    ['a number', 3],
    ['a boolean', true],
    ['a user', user],
    ['an array of users', [user]],
    ['a mixed array', [option('iOS'), 'Android']],
    ['an object without a value', { name: 'Medium', id: '3' }]
  ])('drops a custom field holding %s', (_, value) => {
    expect(fieldsOf({ customfield_10000: value })).toEqual([]);
  });

  it('keeps comments in order with author display name and day, dropping empty ones', () => {
    expect(
      renderWorkItem({
        comment: {
          comments: [
            {
              author: user,
              created: '2026-11-20T15:04:05.000+0000',
              body: doc('Tested on three clients')
            },
            { author: { accountId: 'acc-2' }, created: 'yesterday', body: 'Agreed.' },
            { author: user, created: '2026-11-21T09:00:00.000+0000', body: doc('') }
          ],
          total: 3
        }
      }).comments
    ).toEqual([
      { author: 'Pat Person', date: '2026-11-20', text: 'Tested on three clients' },
      { author: 'Unknown', date: null, text: 'Agreed.' }
    ]);
  });

  it('lets no value of a user object through', () => {
    const rendered = JSON.stringify(
      renderWorkItem({
        summary: 'S',
        reporter: user,
        parent: { key: 'HAY-1', fields: { summary: 'Epic', assignee: user } },
        customfield_10030: user,
        customfield_10031: [user],
        comment: {
          comments: [{ author: user, updateAuthor: user, created: '2026-11-20', body: 'Hi there' }]
        }
      })
    );
    for (const value of [
      user.accountId,
      user.emailAddress,
      user.self,
      'internal.example',
      'Europe/London'
    ]) {
      expect(rendered).not.toContain(value);
    }
    expect(rendered).toContain('Pat Person');
  });
});
