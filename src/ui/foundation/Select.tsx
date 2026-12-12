import { For, omit, Show } from 'solid-js';
import type { JSX } from '@solidjs/web';

export type SelectOption<T> = {
	readonly value: T;
	readonly label: string;
	readonly disabled?: boolean;
};

export type SelectProps<T> = {
	readonly options: ReadonlyArray<SelectOption<T>>;
	readonly value: T | null;
	readonly onChoose: (value: T) => unknown;
	readonly keyOf?: (value: T) => string;
	readonly placeholder?: string;
} & Omit<JSX.SelectHTMLAttributes<HTMLSelectElement>, 'value' | 'onChange' | 'children'>;

export function Select<T>(props: SelectProps<T>): JSX.Element {
	const rest = omit(props, 'options', 'value', 'onChoose', 'keyOf', 'placeholder');
	const keyOf = (value: T): string => (props.keyOf ? props.keyOf(value) : String(value));
	const shownKey = (): string => (props.value === null ? '' : keyOf(props.value));
	return (
		<select
			{...rest}
			value={shownKey()}
			onChange={async (event) => {
				const select = event.currentTarget;
				const chosen = props.options.find((option) => keyOf(option.value) === select.value);
				try {
					if (chosen) await props.onChoose(chosen.value);
				} finally {
					select.value = shownKey();
				}
			}}
		>
			<Show when={props.value === null}>
				<option value="" disabled>
					{props.placeholder ?? ''}
				</option>
			</Show>
			<For each={props.options} keyed={(option) => keyOf(option.value)}>
				{(option) => (
					<option value={keyOf(option().value)} disabled={option().disabled}>
						{option().label}
					</option>
				)}
			</For>
		</select>
	);
}
