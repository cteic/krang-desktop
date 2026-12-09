import cteicPrettierConfig from '@cteic/prettier-config';

/** @type {import('prettier').Config} */
export const prettierConfig = cteicPrettierConfig;

/**
 * @param {import('prettier').Config} [overrides]
 * @returns {import('prettier').Config}
 */
export function createPrettierConfig(overrides = {}) {
  return { ...prettierConfig, ...overrides };
}

export default prettierConfig;
