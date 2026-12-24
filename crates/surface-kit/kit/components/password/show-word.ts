import { island } from "@surface/island";

island("show-word", (_, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const show = (on: boolean) => {
    input.type = on ? "text" : "password";
    parts.show.ariaPressed = String(on);
  };
  // A password manager only offers to keep what is sent from a password field.
  input.form?.addEventListener("submit", () => show(false), { signal, capture: true });
  return {
    show() {
      show(input.type === "password");
    },
  };
});
