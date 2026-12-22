import { alpha, Box, styled } from "@mui/material";

export const ProfileBox = styled(Box)(({
  theme,
  "aria-selected": selected,
}) => {
  const { mode, primary, text } = theme.palette;

  // glass card like LuckyForAndroid; selected gets a purple border
  const backgroundColor =
    mode === "light" ? "rgba(255, 255, 255, 0.6)" : "rgba(40, 40, 48, 0.5)";
  const borderColor = selected
    ? alpha(primary.main, 0.65)
    : mode === "light"
      ? "rgba(0, 0, 0, 0.15)"
      : "rgba(255, 255, 255, 0.24)";

  const color = selected
    ? text.secondary
    : alpha(text.secondary, mode === "light" ? 1 : 0.85);

  const h2color = selected
    ? mode === "light"
      ? primary.main
      : primary.light
    : text.primary;

  return {
    position: "relative",
    width: "100%",
    display: "block",
    cursor: "pointer",
    textAlign: "left",
    borderRadius: 24,
    border: `1px solid ${borderColor}`,
    boxShadow: "none",
    backdropFilter: "blur(20px)",
    padding: "10px 14px",
    boxSizing: "border-box",
    backgroundColor,
    color,
    "& h2": { color: h2color },
  };
});
