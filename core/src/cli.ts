#!/usr/bin/env node
const [command] = process.argv.slice(2);

if (!command || command === '--help') {
  process.stdout.write('usage: cicerone <command> [args]\n');
  process.exit(0);
}

process.stderr.write(`cicerone: unknown command '${command}'\n`);
process.exit(2);
