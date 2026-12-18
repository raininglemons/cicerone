import { defineConfig } from 'vitest/config';

const globalSetup = ['e2e/harness/tmpRoot.ts'];

export default defineConfig({
  test: {
    passWithNoTests: true,
    projects: [
      { extends: true, test: { name: 'unit', include: ['src/**/*.test.ts'], globalSetup } },
      {
        extends: true,
        test: {
          name: 'e2e',
          include: ['e2e/**/*.e2e.ts'],
          testTimeout: 60_000,
          hookTimeout: 60_000,
          globalSetup
        }
      }
    ]
  }
});
