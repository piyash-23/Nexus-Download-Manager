export default function Placeholder({ title }: { title: string }) {
  return (
    <div className="p-8">
      <h1 className="text-lg font-semibold capitalize">{title}</h1>
      <p className="text-mute">Not available yet.</p>
    </div>
  );
}
