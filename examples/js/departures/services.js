export const stops = new Map([
    ["NF", { name: "North Ferry", gate: 2 }],
    ["GW", { name: "Glassworks", gate: 1 }],
    ["IP", { name: "Island Park", gate: 4 }],
    ["WS", { name: "West Strand", gate: 3 }]
]);

export class Timetable {
    #next = 0;

    services() {
        const routes = [...stops.keys()];
        return [0, 1, 2].map(offset => {
            const index = this.#next + offset;
            const minutes = (470 + index * 15) % 1440;
            const hh = String(Math.floor(minutes / 60)).padStart(2, "0");
            const mm = String(minutes % 60).padStart(2, "0");
            return { time: hh + ":" + mm, ...stops.get(routes[index % routes.length]) };
        });
    }

    advance() {
        this.#next = (this.#next + 1) % 96;
    }
}
