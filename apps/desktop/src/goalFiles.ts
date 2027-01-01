// Preserve explicit authorizations when constructing the goal request.
export function goalFiles(value: string) {
  return Array.from(
    new Set(
      value
        .split("\n")
        .map((s) => s.trim())
        .filter(Boolean),
    ),
  );
}
