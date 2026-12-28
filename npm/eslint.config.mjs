// The launcher is held to the board page's rules, with the board page's tools.
import board from "../board/eslint.config.js";

export default [
  ...board,
  {
    files: ["**/*.js"],
    languageOptions: { parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname } },
  },
];
