function Row({ tone, children }) {
  return <div className="row" {...tone}>{children}</div>;
}

export default function Groups({ groups, extra, absent, hidden }) {
  return (
    <div id="groups" {...extra} className="gap-4">
      {groups.map(group => (
        <React.Fragment key={group.id}>
          <Row tone={group.tone}>{group.name}</Row>
        </React.Fragment>
      ))}
      <React.Fragment>
        <span {...hidden} className="text-sm">Note</span>
        <span {...absent}>Spread</span>
      </React.Fragment>
    </div>
  );
}
