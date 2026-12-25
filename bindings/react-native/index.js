// String hosts work with React.createElement or a classic JSX factory.
export const View = "View";
export const Text = "Text";

function flatten(style, out) {
  if (style == null || style === false || style === "" || style === 0) return;
  if (Array.isArray(style)) {
    for (const part of style) flatten(part, out);
  } else if (typeof style === "object") {
    for (const [key, value] of Object.entries(style)) out[key] = value;
  } else {
    throw new TypeError("Expected a style object or array");
  }
}

const pixels = value => Number.isSafeInteger(value) && value >= 0;
const color = value => typeof value === "string" && /^#[\da-f]{6}$/i.test(value);
const boxStyles = { width: pixels, height: pixels, padding: pixels, borderRadius: pixels, backgroundColor: color };
const textStyles = {
  ...boxStyles,
  color,
  fontSize: pixels,
  fontWeight: value => Number.isInteger(value) && value >= 1 && value <= 1000,
  fontStyle: value => value === "normal" || value === "italic",
  letterSpacing: Number.isFinite,
};

function host(type, { style, nativeID, accessibilityLabel, children, ...rest }) {
  for (const name of Object.keys(rest)) throw new TypeError(`Unsupported ${type} prop ${name}`);
  const fields = Object.create(null);
  flatten(style, fields);
  const props = { style: {} };
  if (nativeID != null) {
    if (typeof nativeID !== "string") throw new TypeError("Expected a string nativeID");
    props.id = nativeID;
  }
  if (accessibilityLabel != null) {
    if (typeof accessibilityLabel !== "string") throw new TypeError("Expected a string accessibilityLabel");
    props["aria-label"] = accessibilityLabel;
  }
  let tag = type === View ? "view" : "span";
  const styles = type === View ? boxStyles : textStyles;
  for (let [name, value] of Object.entries(fields)) {
    if (value == null) continue;
    if (type === View && name === "flexDirection" && ["row", "column"].includes(value)) {
      if (value === "row") tag = "hstack";
      continue;
    }
    if (type === Text && name === "fontWeight") {
      if (value === "bold") value = 700;
      if (value === "normal") value = 400;
      if (typeof value === "string" && /^[1-9]00$/.test(value)) value = Number(value);
    }
    if (!Object.hasOwn(styles, name) || !styles[name](value)) {
      throw new TypeError(`Unsupported ${type} style ${name}`);
    }
    props.style[name] = value;
  }
  return { tag, props, children };
}

// Only fixed tags and generated paths enter JSX. All application data travels as JSON.
export function snapshot(root) {
  const context = {};
  let next = 0;
  function bind(value) {
    const name = `v${next++}`;
    context[name] = value;
    return `props.${name}`;
  }
  function render(node, parent) {
    if (parent) {
      if (node == null || typeof node === "boolean") return "";
      if (Array.isArray(node)) return node.map(child => render(child, parent)).join("");
      if (parent === Text && (typeof node === "string" || Number.isFinite(node))) {
        return `{${bind(node)}}`;
      }
    }
    const { type, props } = node ?? {};
    if (type !== View && type !== Text) throw new TypeError("Expected a View or Text host");
    if (parent === Text && type !== Text) throw new TypeError("View inside Text");
    const element = host(type, props);
    const { tag, children } = element;
    return `<${tag} {...${bind(element.props)}}>${render(children, type)}</${tag}>`;
  }
  const jsx = `export default function Screen(props) { return ${render(root)}; }`;
  return { jsx, context };
}
