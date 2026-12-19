/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        surface: {
          950: "#090a0f",
          900: "#0f111a",
          850: "#151824",
          800: "#1b1f2e",
          700: "#262b3d",
          600: "#343b52",
        },
        accent: {
          DEFAULT: "#fe2c55",
          hover: "#ff476c",
          cyan: "#25f4ee",
        },
      },
    },
  },
  plugins: [],
};
