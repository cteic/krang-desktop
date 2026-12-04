import { format } from 'prettier';
import { describe, expect, it } from 'vitest';

import cteicPrettierConfig from '@cteic/prettier-config';

import defaultConfig, { createPrettierConfig, prettierConfig } from './base.js';

describe('prettier base config', () => {
  it('exports the shared settings as the default export', () => {
    expect(defaultConfig).toBe(prettierConfig);
    expect(prettierConfig).toBe(cteicPrettierConfig);
    expect(prettierConfig).toMatchObject({ printWidth: 100, singleQuote: true, semi: true });
  });

  it('formats TypeScript with single quotes, semicolons and trailing commas', async () => {
    const source = 'const name = "work"\nexport const list = [\n  name\n]\n';
    const output = await format(source, { ...prettierConfig, parser: 'typescript' });

    expect(output).toBe("const name = 'work';\nexport const list = [name];\n");
  });

  it('sorts imports: built-ins and packages, then relative paths', async () => {
    const source =
      "import { b } from './b';\nimport { a } from 'a';\nimport path from 'node:path';\n";
    const output = await format(source, { ...prettierConfig, parser: 'typescript' });

    expect(output).toBe(
      "import path from 'node:path';\nimport { a } from 'a';\n\nimport { b } from './b';\n"
    );
  });

  it('lets a consumer override one setting without mutating the base', () => {
    const config = createPrettierConfig({ printWidth: 80 });

    expect(config.printWidth).toBe(80);
    expect(config.singleQuote).toBe(true);
    expect(prettierConfig.printWidth).toBe(100);
  });
});
