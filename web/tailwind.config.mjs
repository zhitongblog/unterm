/** @type {import('tailwindcss').Config} */
export default {
  content: ["./src/**/*.{astro,html,js,jsx,md,mdx,svelte,ts,tsx,vue}"],
  theme: {
    extend: {
      colors: {
        // Unterm v0.75 Liquid Obsidian × SoloMD Warm Tangerine palette:
        // deep warm obsidian canvas (#0e0e0c), luminous tangerine primary
        // accent (#ff9f40) that stays crisp on dark surfaces and high-contrast
        // behind dark CTA text, and warm apricot highlights (#ffb86c).
        notion: {
          bg: "#0e0e0c",         // page background — Liquid Obsidian
          surface: "#171614",    // cards — refined obsidian surface
          sunken: "#0a0a09",     // inset panels / code wells
          ink: "#f4f1ea",        // headings + primary text — warm parchment
          muted: "#a8a29e",      // secondary text — stone neutral
          faint: "#78716c",      // tertiary / captions
          border: "#262420",     // subtle warm hairline
          borderStrong: "#3a3631",
          green: "#ff9f40",      // primary accent / CTA fill — luminous warm tangerine
          teal: "#ffb86c",       // hover / bright accent text — warm apricot
          blue: "#fb923c",       // links / secondary warm highlight
          selbg: "#211f1c",      // selection / soft highlight bg
        },
      },
      fontFamily: {
        sans: [
          "ui-sans-serif",
          "system-ui",
          "-apple-system",
          "BlinkMacSystemFont",
          "Segoe UI",
          "Helvetica Neue",
          "Noto Sans",
          "Noto Sans CJK SC",
          "Noto Sans CJK TC",
          "Noto Sans JP",
          "Noto Sans KR",
          "Noto Sans Devanagari",
          "sans-serif",
        ],
        mono: [
          "ui-monospace",
          "SFMono-Regular",
          "Menlo",
          "Monaco",
          "Consolas",
          "Liberation Mono",
          "Courier New",
          "monospace",
        ],
      },
    },
  },
  plugins: [],
};
