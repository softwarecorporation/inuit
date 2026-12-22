function Card({ frame, children }) {
  return <main {...frame} className="gap-2">{children}</main>;
}

function Title(props) {
  return <span style={{ color: props.ink, fontSize: 24 }}>{props.children}</span>;
}

export default function Route({ frame, title }) {
  return (
    <Card frame={frame}>
      <>
        <Title ink="#163c36">{title}</Title>
        <span className="text-sm">Platform six</span>
      </>
    </Card>
  );
}
