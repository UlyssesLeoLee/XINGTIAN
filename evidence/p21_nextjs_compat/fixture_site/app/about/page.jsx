import Link from 'next/link';
export default function AboutPage() {
  return (
    <main>
      <h1 id="about-title">About Page</h1>
      <p id="about-body">Client route target rendered</p>
      <Link id="to-home" href="/">Back Home</Link>
    </main>
  );
}
