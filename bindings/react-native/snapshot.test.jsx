/** @jsxRuntime classic */
/** @jsx host */
import { expect, test } from "bun:test";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { snapshot, Text, View } from "./index.js";

function host(type, props, ...children) {
  return { type, props: { ...props, children } };
}

test("native hosts render the same tree and pixels as a Crepus screen", () => {
  const base = { padding: 4, backgroundColor: "#dcebe2", borderRadius: 9 };
  const { jsx, context } = snapshot(
    <View nativeID="station" style={[base, false, [null, { padding: 12, flexDirection: "row" }]]}>
      <Text accessibilityLabel="Pier" style={{ color: "#183728", fontSize: 20, fontWeight: "bold" }}>Dock</Text>
      <Text style={{ fontSize: 20 }}>{" "}{17}</Text>
    </View>
  );
  const reference = `hstack #station p-[12px] bg-[#dcebe2] rounded-[9px]
  span text-[#183728] text-[20px] font-[700] aria-label="Pier"
    "Dock"
  span text-[20px]
    " 17"
`;
  const root = resolve(import.meta.dir, "../..");
  const dir = mkdtempSync(resolve(tmpdir(), "inuit-native-"));
  try {
    writeFileSync(`${dir}/screen.jsx`, jsx);
    writeFileSync(`${dir}/screen.crepus`, reference);
    writeFileSync(`${dir}/props.json`, JSON.stringify(context));
    for (const ext of ["jsx", "crepus"]) {
      const result = Bun.spawnSync([
        process.env.INUIT ?? `${root}/target/debug/inuit`, "render", `${dir}/screen.${ext}`,
        "--context", `${dir}/props.json`, "--font", `${root}/examples/fonts/Geist-Regular.ttf`,
        "--width", "180", "--height", "64", "--tree", `${dir}/${ext}.json`, "--snap", `${dir}/${ext}.png`,
      ]);
      if (result.exitCode !== 0) throw new Error(result.stderr.toString());
    }
    const [dock, number] = JSON.parse(readFileSync(`${dir}/jsx.json`, "utf8")).accessibility;
    expect(dock.label).toBe("Pier");
    expect(dock.rect.slice(0, 2)).toEqual([12, 12]);
    expect(number.rect[1]).toBe(dock.rect[1]);
    expect(number.rect[0]).toBeGreaterThan(dock.rect[0]);
    for (const format of ["json", "png"]) {
      expect(readFileSync(`${dir}/jsx.${format}`).equals(readFileSync(`${dir}/crepus.${format}`))).toBe(true);
    }
  } finally {
    rmSync(dir, { recursive: true });
  }
});

test("text stays data and later styles can reset earlier values", () => {
  const label = "</span>{props.secret}";
  const screen = snapshot(<Text accessibilityLabel="Gate" style={[{ color: "#ffffff" }, { color: null }]}>{label}</Text>);
  expect(screen.jsx).not.toContain(label);
  expect(Object.values(screen.context)).toEqual([{ "aria-label": "Gate", style: {} }, label]);
});

test("reject unsupported hosts, props, styles and child placement", () => {
  expect(() => snapshot(<View>raw</View>)).toThrow(/host/);
  expect(() => snapshot(<Text><View /></Text>)).toThrow(/inside Text/);
  expect(() => snapshot(host("Image", {}))).toThrow(/host/);
  expect(() => snapshot(<View onTouchStart={() => {}} />)).toThrow(/onTouchStart/);
  expect(() => snapshot(<View style={{ width: "50%" }} />)).toThrow(/width/);
  expect(() => snapshot(<Text style={{ transform: [] }} />)).toThrow(/transform/);
});
