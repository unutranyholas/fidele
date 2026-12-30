/** Bits of Pele's text styles. */
const [BOLD, MONO, RAISED_OR_LOWERED] = [1, 4, 24];

/** Pele draws raised and lowered text smaller by this. */
const SMALLER = 1.2;

/** For a letter the reader didn't measure. */
const USUAL_WIDTH = 0.6;

const measuredBy = (letters) => ({
  width(text, size, style) {
    const face = style & MONO ? 2 : style & BOLD ? 1 : 0;
    const width = Array.from(text).reduce((sum, letter) => sum + (letters[letter]?.[face] ?? USUAL_WIDTH), 0);

    return (width * size) / (style & RAISED_OR_LOWERED ? SMALLER : 1);
  },
});

/** A click is written in several ways, and each kind of diagram knows only some; all know `href`. */
const withPlainClicks = (text) => text.replaceAll(/^(\s*click\s+\S+\s+)(?="code:[^"\n]*"\s*$)/gm, "$1href ");

globalThis.draw = (asked) => {
  const { pele } = globalThis;
  const { text: written, fontSize, maxWidth, letters } = JSON.parse(asked);
  const text = withPlainClicks(written);
  const options = { linkSchemes: ["code"], fontSize, measurer: measuredBy(letters) };

  try {
    const natural = pele.render(text, options);
    const { svg, width, height } = natural.width > maxWidth ? pele.render(text, { ...options, maxWidth }) : natural;

    return JSON.stringify({ kind: "drawn", svg, width, height });
  } catch (error) {
    return JSON.stringify({ kind: "failed", problem: String(error) });
  }
};
