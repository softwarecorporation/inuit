function Frame({ frame, ink, title, children }) {
  return <main {...frame} className="gap-2" {...ink}>{children}</main>;
}

export default function Route({ frame, ink, title }) {
  return (
    <Frame {...{ frame, ...null }} ink={ink} title={title}>
      <>
        <span {...{ "aria-label": title }} style={{ ...{ fontWeight: 600 }, fontSize: 24 }}>{title}</span>
        <span {...{ children: "Platform six" }} className="text-sm"/>
      </>
    </Frame>
  );
}
