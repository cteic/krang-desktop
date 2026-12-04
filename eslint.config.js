import { createEslintConfig } from '@krang-desktop/eslint-config/base';

export default createEslintConfig({
  tsconfigRootDir: import.meta.dirname,
  ignores: ['packages/*-config/fixtures/**'],
});
