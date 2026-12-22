function Row({ name, onClick }) {
  return <button onClick={onClick}><span>{name}</span></button>;
}

export default function List({ rows, shown, onPick }) {
  return (
    <div id="list" className="flex flex-col">
      {rows.map(row => <Row key={row.id} name={row.name} onClick={onPick} />)}
      {shown && <span id="note">Picked</span>}
    </div>
  );
}
