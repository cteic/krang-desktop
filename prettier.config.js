import shared from '@cteic/prettier-config';

// krang-desktop keeps trailing commas everywhere and skips import sorting,
// so adopting the shared preset reformats no files.
const { semi, singleQuote, printWidth, tabWidth } = shared;

/** @type {import('prettier').Config} */
const config = {
  semi,
  singleQuote,
  printWidth,
  tabWidth,
  trailingComma: 'all',
};

export default config;
