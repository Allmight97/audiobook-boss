import { flush } from 'solid-js';
import { createSignal } from 'solid-js';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { CoverImage } from './CoverImage';

describe('CoverImage', () => {
	afterEach(cleanup);

	it('loads lazily, fades in once loaded, and shows a state instead of a broken image', async () => {
		const [src, setSrc] = createSignal<string | null>(null);
		render(() => (
			<CoverImage
				src={src()}
				alt="Book"
				testId="cover"
				missing={<span>No Art</span>}
				failed={<span>Preview failed</span>}
			/>
		));
		expect(screen.getByText('No Art')).toBeInTheDocument();

		setSrc('abb-cover://localhost/one');
		const image = await screen.findByTestId('cover');
		expect(image).toHaveAttribute('loading', 'lazy');
		expect(image).toHaveAttribute('data-state', 'loading');
		fireEvent.load(image);
		flush();
		expect(image).toHaveAttribute('data-state', 'ready');

		setSrc('abb-cover://localhost/two');
		const next = await screen.findByTestId('cover');
		expect(next).toHaveAttribute('data-state', 'loading');
		fireEvent.error(next);
		flush();
		expect(await screen.findByText('Preview failed')).toBeInTheDocument();
		expect(screen.queryByTestId('cover')).toBeNull();
		expect(screen.queryByRole('button')).toBeNull();
	});

	it('renders a retry button only when retryable and stops click propagation', async () => {
		let parentClicked = 0;
		render(() => (
			<div
				role="presentation"
				onClick={() => {
					parentClicked += 1;
				}}
			>
				<CoverImage
					src="abb-cover://localhost/flaky"
					alt="Book"
					testId="cover"
					retryable
					failed={<span>Retry cover</span>}
				/>
			</div>
		));
		fireEvent.error(await screen.findByTestId('cover'));
		flush();

		const button = await screen.findByRole('button', { name: 'Retry cover' });
		fireEvent.click(button);
		flush();

		expect(parentClicked).toBe(0);
		expect(await screen.findByTestId('cover')).toHaveAttribute('data-retry', '1');
	});
});
