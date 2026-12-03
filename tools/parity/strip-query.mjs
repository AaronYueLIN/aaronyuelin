export async function resolve(specifier, context, nextResolve) {
  const q = specifier.indexOf('?');
  const clean = q >= 0 ? specifier.slice(0, q) : specifier;
  return nextResolve(clean, context);
}
