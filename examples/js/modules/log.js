export let total = 0;
export function record(label) {
    total++;
    return total + ". " + label;
}
