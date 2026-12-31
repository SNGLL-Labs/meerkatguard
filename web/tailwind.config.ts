import type { Config } from "tailwindcss";

const config: Config = {
  content: ["./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        // Light theme is the default (see globals.css overrides for slate text on light surfaces).
        ink: "#0f172a",
        panel: "#ffffff",
        accent: "#FF6A00", // intense orange from the MeerkatGuard logo shield
        danger: "#dc2626",
        warn: "#d97706",
      },
    },
  },
  plugins: [],
};
export default config;
