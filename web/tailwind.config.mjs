/** @type {import('tailwindcss').Config} */
export default {
  content: ["./src/**/*.{astro,html,js,jsx,md,mdx,svelte,ts,tsx,vue}"],
  theme: {
    extend: {
      colors: {
        // Unterm v0.75 Liquid Obsidian × SoloMD Warm Ember Orange palette:
        // warm smoked-obsidian canvas (#0e0e0c), parchment ink (#f4f1ea), and
        // SoloMD burnt-ember / luminous-tangerine accents (#ea580c / #ff9f40).
        notion: {
          bg: "#0e0e0c",         // page background — Liquid Obsidian
          surface: "#181715",    // cards — elevated smoked obsidian glass
          sunken: "#0a0a09",     // inset panels / code wells
          ink: "#f4f1ea",        // headings + primary text — warm parchment
          muted: "#a8a29e",      // secondary text — warm stone
          faint: "#78716c",      // tertiary / captions
          border: "#2a2825",     // warm glass hairline
          borderStrong: "#3d3934",
          green: "#ea580c",      // primary accent / fills — SoloMD burnt ember orange
          teal: "#ff9f40",       // brighter accent text / hover — SoloMD luminous tangerine
          blue: "#fb923c",       // links / warm orange highlight
          selbg: "#24211e",      // selection / soft warm glass highlight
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
