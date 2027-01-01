import Link from 'next/link';
import Counter from './counter.jsx';
import Field from './field.jsx';
export default function HomePage() {
  return (
    <main>
      <h1>XT Next Fixture</h1>
      <p id="ssr-text">SSR ready</p>
      <Counter />
      <Field />
      <Link id="to-about" href="/about">Go About</Link>
    </main>
  );
}
