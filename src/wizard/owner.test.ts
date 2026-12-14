import { describe, expect, it } from 'vitest';

import { parseOwnerStatus } from './owner.ts';

/** The JSON `setup.rs` sends, as its serialization test pins it. */
const SENT = {
    owner: null,
    candidate: { id: 42, name: 'Alex Morgan', username: 'alexm' },
    problem: null,
};

describe('parseOwnerStatus', () => {
    it('reads what setup.rs sends', () => {
        expect(parseOwnerStatus(SENT)).toEqual(SENT);
    });

    it('reads a bound owner and a failed read', () => {
        const bound = {
            owner: { id: 42, name: 'Alex Morgan (@alexm)', username: null },
            candidate: null,
            problem: 'offline',
        };
        expect(parseOwnerStatus(bound)).toEqual(bound);
    });

    it('takes an unknown problem for an internal one', () => {
        expect(parseOwnerStatus({ ...SENT, problem: 'down' })).toEqual({
            ...SENT,
            problem: 'internal',
        });
    });

    it.each([
        ['null', null],
        [
            'a candidate without an id',
            { ...SENT, candidate: { name: 'A', username: null } },
        ],
        ['an owner as a string', { ...SENT, owner: 'Alex' }],
        ['a numeric problem', { ...SENT, problem: 1 }],
    ])('refuses %s', (_, value) => {
        expect(parseOwnerStatus(value)).toBeInstanceOf(Error);
    });
});
