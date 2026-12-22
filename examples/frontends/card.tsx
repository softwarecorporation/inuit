interface Props {
  frame: { id: string; className: string; style: React.CSSProperties };
  title: string;
}

function Title({ text }: { text: string }) {
  return <span style={{ color: '#163c36', fontSize: 24 }}>{text}</span>;
}

export default function Route({ frame, title }: Props): JSX.Element {
  return (
    <main {...frame} className="gap-2">
      <Title text={title} />
      <span className="text-sm">Platform six</span>
    </main>
  );
}
