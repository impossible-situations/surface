import { island } from "@surface/island";

island("ui-password", (_, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const show = (on: boolean) => {
    input.type = on ? "text" : "password";
    parts.show.ariaPressed = String(on);
  };
  input.form?.addEventListener("submit", () => show(false), { signal, capture: true });
  input.form?.addEventListener("reset", () => show(false), { signal });
  return {
    show() {
      show(input.type === "password");
    },
  };
});
