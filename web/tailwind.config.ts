import type { Config } from "tailwindcss";

const config: Config = {
  content: ["./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        ink: "#0b1220",
        panel: "#111a2e",
        accent: "#2dd4bf",
        danger: "#f87171",
        warn: "#fbbf24",
      },
    },
  },
  plugins: [],
};
export default config;
