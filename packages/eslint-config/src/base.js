import { defineConfig } from 'eslint/config';

import { createConfig } from '@cteic/eslint-config';

export const LINTED_FILES = ['**/*.{ts,tsx,mts,cts,js,jsx,mjs,cjs}'];

export const TYPESCRIPT_FILES = ['**/*.{ts,tsx,mts,cts}'];

export const DEFAULT_IGNORES = ['**/target/**'];

export const ENUM_MESSAGE = 'Do not use enum. Use a const object or a union type.';

export const TOP_LEVEL_ARROW_MESSAGE =
  'Use a function declaration for a top-level function. Arrow functions are for callbacks only.';

/** @type {import('eslint').Linter.RulesRecord} */
export const banRules = {
  'no-restricted-syntax': [
    'error',
    { selector: 'TSEnumDeclaration', message: ENUM_MESSAGE },
    {
      selector: 'Program > VariableDeclaration > VariableDeclarator > ArrowFunctionExpression',
      message: TOP_LEVEL_ARROW_MESSAGE,
    },
    {
      selector:
        'Program > ExportNamedDeclaration > VariableDeclaration > VariableDeclarator > ArrowFunctionExpression',
      message: TOP_LEVEL_ARROW_MESSAGE,
    },
    {
      selector: 'Program > ExportDefaultDeclaration > ArrowFunctionExpression',
      message: TOP_LEVEL_ARROW_MESSAGE,
    },
  ],
};

/** @type {import('eslint').Linter.RulesRecord} */
export const typeScriptBanRules = {
  '@typescript-eslint/consistent-type-definitions': ['error', 'interface'],
};

/**
 * @typedef {object} EslintConfigOptions
 * @property {string} [tsconfigRootDir] Directory that holds the consuming package's tsconfig.json.
 * @property {string[]} [ignores] Extra ignore globs, relative to the consuming package.
 * @property {string[]} [oversized] Files exempt from the size rules only.
 */

/**
 * @param {EslintConfigOptions} [options]
 * @returns {import('eslint').Linter.Config[]}
 */
export function createEslintConfig(options = {}) {
  const { tsconfigRootDir, ignores = [], oversized = [] } = options;
  const presetOptions = {
    ignores: [...DEFAULT_IGNORES, ...ignores],
    oversized,
    ...(tsconfigRootDir === undefined ? {} : { tsconfigRootDir }),
  };

  return defineConfig(
    ...createConfig(presetOptions),
    { files: LINTED_FILES, rules: banRules },
    { files: TYPESCRIPT_FILES, rules: typeScriptBanRules }
  );
}
